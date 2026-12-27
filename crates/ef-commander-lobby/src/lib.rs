//! 2-6 player Commander rooms, Rule 0 negotiation, turn ropes, redaction, spectator feed, reconnect, and emotes.
#![forbid(unsafe_code)]

pub mod ante_consensus_handshake;
pub mod auto_pass_and_visibility;
pub mod emotes;
pub mod lobby_privacy_bracket_and_ante_audit;
pub mod lobby_visibility_rule0_and_ready_bounds;
pub mod reconnect;
pub mod redaction;
pub mod room;
pub mod timers;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

pub use ante_consensus_handshake::{
    ANTE_HANDSHAKE_KANI_HARNESS_COUNT, HANDSHAKE_SEAT_COUNT, HandshakeBlockReason,
    HandshakeReadinessReport, LobbyHandshakePolicy, SeatHandshakeAttestation,
    can_inspect_lobby_decklist, check_handshake_launch_gate, evaluate_handshake_readiness,
};
pub use auto_pass_and_visibility::{
    AutoPassPolicy, DecklistPrivacyMode, DecklistProjectionMask, HostDeckValidationResult,
    LobbyAdminPrivacyConfig, LobbyPrivacyError, PriorityDecision, PriorityHoldReason,
    PriorityPassReason, PriorityPassResolver, PriorityResolutionTrace, PriorityRoundOutcome,
    ProjectedDecklistView, SeatLegalActionSummary, decklist_projection_mask,
    evaluate_priority_decision,
};
pub use emotes::{
    DEFAULT_EMOTE_COOLDOWN_MS, EmoteDelivery, EmoteError, EmoteId, EmoteWheel, MAX_CUSTOM_EMOTE_LEN,
};
pub use lobby_privacy_bracket_and_ante_audit::{
    BracketAdvisoryReport, LOBBY_AUDIT_KANI_HARNESS_COUNT, LOBBY_AUDIT_SEAT_COUNT,
    LobbyAnteConsensusReport, LobbyAuditError, LobbySeatAnteEntry, MAX_COMMANDER_BRACKET,
    MIN_COMMANDER_BRACKET, SeatBracketEntry, ante_enabled_pure, bracket_rank_pure,
    evaluate_lobby_ante_consensus, evaluate_lobby_bracket_advisory,
    evaluate_lobby_privacy_mask_for_viewer, is_valid_bracket_number_pure,
};
pub use lobby_visibility_rule0_and_ready_bounds::{
    HostActionKind, LobbyBoundsError, LobbyLaunchGuardState, MAX_POD_SEATS, MIN_POD_SEATS,
    authorize_host_action_pure, can_launch_pod_pure, can_viewer_inspect_decklist_pure,
    full_seat_mask_pure, validate_pod_seat_count_pure,
};
pub use reconnect::{
    CatchUpPacket, ReconnectError, ReconnectTicket, ResumeTokenStore, build_reconnect_catchup,
    derive_resume_token,
};
pub use redaction::{
    DEFAULT_SPECTATOR_DELAY_TICKS, MAX_SPECTATOR_FEED_CAP, RedactedZoneView, SeatZoneSnapshot,
    SpectatorFeed, SpectatorFrame, redact_for_viewer,
};
pub use room::{
    CommanderRoom, DEFAULT_RULE0_TURN_TIMER_SECS, LobbyError, LoggedRoomEvent, MAX_COMMANDER_SEATS,
    MIN_COMMANDER_SEATS, PowerBracket, RoomEvent, RoomPhase, Rule0Agreement, SeatMember,
};
pub use timers::{
    DEFAULT_CHESS_CLOCK_SECS, DEFAULT_EXTENSION_BONUS_SECS, DEFAULT_INITIAL_EXTENSIONS,
    DEFAULT_ROPE_WARNING_SECS, DEFAULT_TURN_ROPE_SECS, RopeTimerState, SeatTimer, TimerEvent,
};

/// Spectator delay gating outcome captured during [`simulate_commander_lobby_session`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorDelayCheck {
    /// Whether the spectator feed withheld the frame prior to delay expiry.
    pub hidden_before_delay: bool,
    /// Whether the spectator feed exposed the redacted frame at delay expiry.
    pub visible_at_delay: bool,
}

/// Deterministic verification summary returned by [`simulate_commander_lobby_session`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySimulationSummary {
    /// Room identifier simulated.
    pub room_id: String,
    /// Number of players seated in the simulated pod.
    pub player_count: usize,
    /// Final room lifecycle phase after launch and reconnect.
    pub final_phase: RoomPhase,
    /// Whether all seats reached Rule 0 consensus.
    pub rule0_consensus: bool,
    /// Whether zero opponent/spectator hidden card names leaked.
    pub redaction_verified: bool,
    /// Sequence of timer events observed across warning and extension firing.
    pub timer_events: Vec<TimerEvent>,
    /// Number of unmuted recipients that received the simulated emote.
    pub emote_deliveries: usize,
    /// Number of missed room events replayed during reconnect catch-up.
    pub reconnect_missed_events: usize,
    /// Spectator circular delay buffer check results.
    pub spectator_delay: SpectatorDelayCheck,
}

/// Runs a deterministic 4-player end-to-end Commander lobby verification cycle.
///
/// Exercises:
/// 1. 4-player room creation and seating.
/// 2. Rule 0 proposal, unanimous consensus, ready check, and match launch.
/// 3. Opponent and spectator hidden-zone redaction checks.
/// 4. Turn-rope warning and automatic extension consumption.
/// 5. Rate-limited HSR emote delivery with one muted recipient.
/// 6. Player disconnect and token-verified reconnect catch-up delta.
/// 7. Delayed spectator buffer gating before and at tick 30.
#[must_use]
pub fn simulate_commander_lobby_session() -> LobbySimulationSummary {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let seats = [p1, p2, p3, p4];

    let mut room = CommanderRoom::new("astral-pod-01", p1, "Stelle", "Galactic Baseballer");
    let _ = room.join(p2, "March 7th", "Six-Phased Ice Control");
    let _ = room.join(p3, "Dan Heng", "Cloud-Piercer Tempo");
    let _ = room.join(p4, "Himeko", "Astral Orbital Burn");

    let agreement = Rule0Agreement {
        power_bracket: PowerBracket::Upgraded3,
        free_first_mulligan: true,
        allow_proxies: false,
        banned_cards_override: vec!["Chaos Orb".to_owned()],
        turn_timer_secs: 30,
        chess_clock_secs: 1800,
    };
    let _ = room.propose_rule0(p1, agreement.clone());
    let _ = room.vote_rule0(p2, true);
    let _ = room.vote_rule0(p3, true);
    let rule0_consensus = room.vote_rule0(p4, true).unwrap_or(false);
    let _ = room.advance_to_ready_check();
    for seat in seats {
        let _ = room.set_ready(seat, true);
    }
    let _ = room.start_match();

    let mut token_store = ResumeTokenStore::new(&room.room_id);
    let ticket_p2 = token_store.issue_ticket(&room, p2, 42);

    let full_seats = vec![
        SeatZoneSnapshot {
            player_id: p1,
            battlefield: vec!["Sol Ring".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            stack: vec![],
            hand: vec!["P1SecretHandCard".to_owned()],
            library_order: vec!["P1SecretTopDeck".to_owned()],
            exile_face_down: vec!["P1SecretFaceDown".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: p2,
            battlefield: vec!["Arcane Signet".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["March 7th, Preservation".to_owned()],
            stack: vec![],
            hand: vec!["P2SecretHandCard".to_owned()],
            library_order: vec!["P2SecretTopDeck".to_owned()],
            exile_face_down: vec![],
        },
        SeatZoneSnapshot {
            player_id: p3,
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            stack: vec![],
            hand: vec!["P3SecretHandCard".to_owned()],
            library_order: vec!["P3SecretTopDeck".to_owned()],
            exile_face_down: vec![],
        },
        SeatZoneSnapshot {
            player_id: p4,
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Himeko, Erudition".to_owned()],
            stack: vec![],
            hand: vec!["P4SecretHandCard".to_owned()],
            library_order: vec!["P4SecretTopDeck".to_owned()],
            exile_face_down: vec![],
        },
    ];

    let p1_view = redact_for_viewer(&full_seats, Some(p1));
    let spectator_view = redact_for_viewer(&full_seats, None);
    let redaction_verified = p1_view.iter().find(|v| v.player_id == p1).is_some_and(|v| {
        v.exposes_card_name("P1SecretHandCard")
            && !v.exposes_card_name("P1SecretTopDeck")
            && !v.exposes_card_name("P1SecretFaceDown")
    }) && p1_view
        .iter()
        .filter(|v| v.player_id != p1)
        .all(|v| v.own_hand.is_none() && !v.exposes_card_name("P2SecretHandCard"))
        && spectator_view.iter().all(|v| {
            v.own_hand.is_none()
                && !v.exposes_card_name("P1SecretHandCard")
                && !v.exposes_card_name("P1SecretTopDeck")
                && !v.exposes_card_name("P1SecretFaceDown")
        });

    let mut timers = RopeTimerState::new(&seats, agreement.turn_timer_secs, 1800, 1);
    let ev_warning = timers.tick(p1, 20);
    let _ = room.record_event(RoomEvent::TimerAlert { event: ev_warning });
    let ev_extension = timers.tick(p1, 10);
    let _ = room.record_event(RoomEvent::TimerAlert {
        event: ev_extension,
    });
    let _ = timers.reset_turn_rope(p1);

    let mut emotes = EmoteWheel::default_for(seats);
    emotes.mute_sender(p4, p1);
    let deliveries = emotes
        .send_emote(p1, EmoteId::HelloTrailblazer, 1000)
        .unwrap_or_default();
    let _ = room.record_event(RoomEvent::EmoteBroadcast {
        sender: p1,
        emote: EmoteId::HelloTrailblazer,
        timestamp_ms: 1000,
    });

    let _ = room.disconnect(p2);
    let reconnect_missed_events = ticket_p2
        .ok()
        .and_then(|ticket| {
            build_reconnect_catchup(&mut room, &full_seats, &ticket, &token_store).ok()
        })
        .map_or(0, |packet| packet.missed_events.len());

    let mut feed = SpectatorFeed::default();
    feed.push_frame(1, &full_seats);
    let spectator_hidden_before_delay = feed.latest_visible(30).is_none();
    let spectator_visible_at_delay = feed
        .latest_visible(31)
        .is_some_and(|frame| frame.views.iter().all(|v| v.own_hand.is_none()));

    LobbySimulationSummary {
        room_id: room.room_id,
        player_count: room.seats.len(),
        final_phase: room.phase,
        rule0_consensus,
        redaction_verified,
        timer_events: vec![ev_warning, ev_extension],
        emote_deliveries: deliveries.len(),
        reconnect_missed_events,
        spectator_delay: SpectatorDelayCheck {
            hidden_before_delay: spectator_hidden_before_delay,
            visible_at_delay: spectator_visible_at_delay,
        },
    }
}
