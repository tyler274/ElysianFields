//! Live tournament spectator & caster overlay HUD with delayed feeds, win-probability curves, and clip bookmarks.
#![forbid(unsafe_code)]

pub mod anti_snipe_and_caster_guard;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod commander_broadcast_overlay;
pub mod moments;
pub mod overlay;
pub mod win_prob;

pub use anti_snipe_and_caster_guard::{
    ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT, AntiSnipeDelayRing, AntiSnipeError, AntiSnipeFrame,
    AntiSnipeRingConfig, AntiSnipeSeatPayload, CasterRedactedProjection, CasterRedactedSeatView,
    MAX_ANTI_SNIPE_DELAY_TICKS, MAX_ANTI_SNIPE_RING_CAPACITY, TopDeckOddsBps, clamp_bps,
    compute_top_deck_odds_bps, is_frame_delay_cleared, project_caster_frame_redacted,
    validate_win_prob_bps_distribution,
};

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    BroadcastActionErrorEvent, BroadcastAdvanceTickEvent, BroadcastClipRow, BroadcastHeaderText,
    BroadcastPinClipEvent, BroadcastPushSnapshotEvent, BroadcastRedactionMetrics, BroadcastSeatRow,
    BroadcastSetModeEvent, CasterBoothVisibilityFilter, ReplicatedBroadcastHeader,
    ReplicatedBroadcastSeatPanel, ReplicatedCasterHandPanel, ServerOnlyBroadcastSecret,
    SpectatorBroadcastBevyPlugin, SpectatorBroadcastRoot, SpectatorBroadcastState,
};
pub use commander_broadcast_overlay::{
    BROADCAST_OVERLAY_KANI_HARNESS_COUNT, BroadcastOverlayConfig, CommanderBroadcastOverlay,
    MAX_OVERLAY_TICKER_LEN, OVERLAY_SPOILER_BOOK_5A_INDEX, OVERLAY_TICKER_REDACTED,
    OverlayAnteEscrowBadge, OverlaySeatInput, OverlaySeatView, build_ante_escrow_badge,
    build_commander_broadcast_overlay, normalize_four_seat_chart_bps, overlay_exposed_decklist_len,
    scrub_overlay_ticker_ascii,
};
pub use moments::{
    BroadcastClipReel, ClipBookmark, MomentKind, MomentReelError, bookmark_from_combo_banner,
};
pub use overlay::{
    BroadcastFrame, BroadcastOverlayError, CasterSeatPanel, DelayedCasterFeed,
    SeatBroadcastTelemetry, SpectatorOverlayMode, summarize_stack_highlight,
};
pub use win_prob::{
    LETHAL_COMMANDER_DAMAGE, TOTAL_WIN_PROB_BPS, WinProbHistory, WinProbInput, WinProbSample,
    WinProbSwing, compute_win_probability_bps,
};

use ef_commander_lobby::{DEFAULT_SPECTATOR_DELAY_TICKS, SeatZoneSnapshot};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Deterministic verification report returned by [`simulate_spectator_broadcast_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorBroadcastReport {
    /// Delay ticks enforced across the showcase broadcast.
    pub delay_ticks: u32,
    /// Verified that public spectator mode suppresses all hands and hidden zones.
    pub redaction_gate_verified: bool,
    /// Verified that caster mode reveals hands ONLY after delay expiry.
    pub caster_reveal_verified: bool,
    /// Verified zero live private cards, libraries, or face-down exiles leaked.
    pub zero_live_leak_verified: bool,
    /// Total broadcast frames rendered during the showcase.
    pub frames_rendered: usize,
    /// Representative public delay-redacted frame.
    pub sample_redacted_frame: BroadcastFrame,
    /// Representative delay-cleared caster hand-reveal frame.
    pub sample_caster_frame: BroadcastFrame,
    /// Complete win-probability trendline history recorded during the showcase.
    pub win_prob_history: WinProbHistory,
    /// Largest win-probability swing detected across consecutive showcase ticks.
    pub largest_swing: Option<WinProbSwing>,
    /// Chronological, non-overlapping clip reel pinned during the showcase.
    pub clip_reel: BroadcastClipReel,
    /// Deterministic pretty-printed JSON export of `clip_reel`.
    pub exported_reel_json: String,
}

fn showcase_seat_snapshots() -> Vec<SeatZoneSnapshot> {
    vec![
        SeatZoneSnapshot {
            player_id: PlayerId(1),
            battlefield: vec!["Sol Ring".to_owned(), "Astral Express".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            stack: vec!["Galactic Swing".to_owned()],
            hand: vec!["P1DelayedHandCard".to_owned(), "Deflecting Swat".to_owned()],
            library_order: vec!["P1NeverLeakTopDeck".to_owned()],
            exile_face_down: vec!["P1NeverLeakFaceDown".to_owned()],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(2),
            battlefield: vec!["Arcane Signet".to_owned()],
            graveyard: vec!["Counterspell".to_owned()],
            exile_face_up: vec![],
            command_zone: vec!["March 7th, Preservation".to_owned()],
            stack: vec![],
            hand: vec!["P2DelayedHandCard".to_owned()],
            library_order: vec!["P2NeverLeakTopDeck".to_owned()],
            exile_face_down: vec![],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(3),
            battlefield: vec!["Cloud-Piercer Spear".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            stack: vec![],
            hand: vec!["P3DelayedHandCard".to_owned()],
            library_order: vec!["P3NeverLeakTopDeck".to_owned()],
            exile_face_down: vec![],
        },
        SeatZoneSnapshot {
            player_id: PlayerId(4),
            battlefield: vec!["Orbital Forge".to_owned()],
            graveyard: vec![],
            exile_face_up: vec![],
            command_zone: vec!["Himeko, Erudition".to_owned()],
            stack: vec![],
            hand: vec!["P4DelayedHandCard".to_owned()],
            library_order: vec!["P4NeverLeakTopDeck".to_owned()],
            exile_face_down: vec![],
        },
    ]
}

fn showcase_telemetry(
    p1: (i32, i32, u32),
    p2: (i32, i32, u32),
    p3: (i32, i32, u32),
    p4: (i32, i32, u32),
) -> Vec<SeatBroadcastTelemetry> {
    vec![
        SeatBroadcastTelemetry {
            player_id: PlayerId(1),
            display_name: "Stelle".to_owned(),
            life: p1.0,
            commander_damage_taken: p1.1,
            board_threat: p1.2,
        },
        SeatBroadcastTelemetry {
            player_id: PlayerId(2),
            display_name: "March 7th".to_owned(),
            life: p2.0,
            commander_damage_taken: p2.1,
            board_threat: p2.2,
        },
        SeatBroadcastTelemetry {
            player_id: PlayerId(3),
            display_name: "Dan Heng".to_owned(),
            life: p3.0,
            commander_damage_taken: p3.1,
            board_threat: p3.2,
        },
        SeatBroadcastTelemetry {
            player_id: PlayerId(4),
            display_name: "Himeko".to_owned(),
            life: p4.0,
            commander_damage_taken: p4.1,
            board_threat: p4.2,
        },
    ]
}

struct ShowcaseClipSpec {
    bookmark_id: &'static str,
    kind: MomentKind,
    tick_end: u64,
    headline: &'static str,
    players: &'static [PlayerId],
}

struct ShowcasePhase {
    tick: u64,
    active_turn: PlayerId,
    stack_text: &'static str,
    clip: ShowcaseClipSpec,
    telemetry: Vec<SeatBroadcastTelemetry>,
}

/// Runs a deterministic 4-player spectator broadcast showcase verifying delay gating,
/// caster hand-reveal safety, integer win-probability trendlines, and clip reel JSON export.
#[must_use]
pub fn simulate_spectator_broadcast_showcase() -> SpectatorBroadcastReport {
    let delay_ticks = DEFAULT_SPECTATOR_DELAY_TICKS;
    let mut feed = DelayedCasterFeed::new(delay_ticks);
    let mut history = WinProbHistory::new();
    let mut reel = BroadcastClipReel::new("astral-invitational-game-01");

    let snapshots = showcase_seat_snapshots();
    let phases = [
        ShowcasePhase {
            tick: 10,
            active_turn: PlayerId(1),
            stack_text: "Stelle, Trailblazer",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-01-commander",
                kind: MomentKind::CommanderCast,
                tick_end: 18,
                headline: "Stelle lands early commander",
                players: &[PlayerId(1)],
            },
            telemetry: showcase_telemetry((40, 0, 8), (40, 0, 4), (40, 0, 5), (40, 0, 4)),
        },
        ShowcasePhase {
            tick: 25,
            active_turn: PlayerId(2),
            stack_text: "Counterspell -> Deflecting Swat",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-02-counter-war",
                kind: MomentKind::CounterWar,
                tick_end: 34,
                headline: "Three-spell counter war over the Express",
                players: &[PlayerId(1), PlayerId(2)],
            },
            telemetry: showcase_telemetry((36, 4, 12), (34, 6, 11), (38, 0, 9), (35, 3, 8)),
        },
        ShowcasePhase {
            tick: 42,
            active_turn: PlayerId(3),
            stack_text: "Cloud-Piercer trigger loop",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-03-combo",
                kind: MomentKind::ComboLoopDetected,
                tick_end: 50,
                headline: "Dan Heng chains four consecutive hunt triggers",
                players: &[PlayerId(3), PlayerId(4)],
            },
            telemetry: showcase_telemetry((28, 8, 10), (24, 10, 9), (33, 2, 24), (18, 9, 7)),
        },
        ShowcasePhase {
            tick: 60,
            active_turn: PlayerId(4),
            stack_text: "Orbital Forge phase shift",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-04-boss-phase",
                kind: MomentKind::BossPhaseTwo,
                tick_end: 68,
                headline: "Table escalates into phase two board wipe race",
                players: &[PlayerId(4), PlayerId(1)],
            },
            telemetry: showcase_telemetry((26, 8, 14), (19, 14, 7), (22, 11, 18), (12, 15, 22)),
        },
        ShowcasePhase {
            tick: 75,
            active_turn: PlayerId(1),
            stack_text: "Backstab redirect",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-05-betrayal",
                kind: MomentKind::RaccoonBetrayal,
                tick_end: 82,
                headline: "Stelle flips the truce and redirects the swing",
                players: &[PlayerId(1), PlayerId(3)],
            },
            telemetry: showcase_telemetry((24, 8, 28), (14, 16, 4), (7, 19, 10), (9, 15, 5)),
        },
        ShowcasePhase {
            tick: 90,
            active_turn: PlayerId(1),
            stack_text: "Galactic Swing lethal line",
            clip: ShowcaseClipSpec {
                bookmark_id: "clip-06-lethal",
                kind: MomentKind::LethalSwing,
                tick_end: 96,
                headline: "Stelle closes the pod with a lethal swing",
                players: &[PlayerId(1), PlayerId(2), PlayerId(4)],
            },
            telemetry: showcase_telemetry((24, 8, 34), (0, 21, 0), (5, 19, 6), (0, 15, 0)),
        },
    ];

    let mut frames_rendered = 0usize;
    let mut blocked_before_delay = false;
    let mut sample_redacted: Option<BroadcastFrame> = None;
    let mut sample_caster: Option<BroadcastFrame> = None;

    for phase in &phases {
        let clip = ClipBookmark {
            bookmark_id: phase.clip.bookmark_id.to_owned(),
            kind: phase.clip.kind,
            tick_start: phase.tick,
            tick_end: phase.clip.tick_end,
            headline: phase.clip.headline.to_owned(),
            featured_players: phase.clip.players.to_vec(),
        };
        let _ = reel.pin_moment(clip.clone());

        let win_inputs: Vec<WinProbInput> = phase
            .telemetry
            .iter()
            .map(|t| WinProbInput {
                player_id: t.player_id,
                life: t.life,
                hand_count: snapshots
                    .iter()
                    .find(|s| s.player_id == t.player_id)
                    .map_or(0, |s| s.hand.len()),
                board_threat: t.board_threat,
                commander_damage_taken: t.commander_damage_taken,
            })
            .collect();
        let _ = history.record(phase.tick, &win_inputs);

        feed.push_snapshot(
            phase.tick,
            &snapshots,
            &phase.telemetry,
            phase.active_turn,
            Some(phase.stack_text.to_owned()),
            Some(clip),
        );

        if phase.tick == 10 {
            let early_tick = phase.tick + u64::from(delay_ticks) - 1;
            blocked_before_delay = feed
                .build_frame(early_tick, SpectatorOverlayMode::DelayRedacted)
                .is_none()
                && feed
                    .build_frame(early_tick, SpectatorOverlayMode::CasterHandRevealDelayed)
                    .is_none()
                && feed
                    .try_reveal_hand_at(early_tick, phase.tick, PlayerId(1))
                    .is_err();
        }

        let cleared_tick = phase.tick + u64::from(delay_ticks);
        if let Some(redacted) = feed.build_frame(cleared_tick, SpectatorOverlayMode::DelayRedacted)
        {
            frames_rendered += 1;
            if phase.tick == 75 {
                sample_redacted = Some(redacted);
            }
        }
        if let Some(caster) =
            feed.build_frame(cleared_tick, SpectatorOverlayMode::CasterHandRevealDelayed)
        {
            frames_rendered += 1;
            if phase.tick == 75 {
                sample_caster = Some(caster);
            }
        }
    }

    let sample_redacted_frame = sample_redacted.expect("showcase must produce redacted frame");
    let sample_caster_frame = sample_caster.expect("showcase must produce caster frame");

    let forbidden = [
        "P1NeverLeakTopDeck",
        "P1NeverLeakFaceDown",
        "P2NeverLeakTopDeck",
        "P3NeverLeakTopDeck",
        "P4NeverLeakTopDeck",
    ];
    let redaction_gate_verified = blocked_before_delay
        && !sample_redacted_frame.has_revealed_hands()
        && !sample_redacted_frame.exposes_card_name("P1DelayedHandCard");
    let caster_reveal_verified = sample_caster_frame.has_revealed_hands()
        && sample_caster_frame.exposes_card_name("P1DelayedHandCard");
    let zero_live_leak_verified = forbidden.iter().all(|card| {
        !sample_redacted_frame.exposes_card_name(card)
            && !sample_caster_frame.exposes_card_name(card)
    });

    let exported_reel_json = reel
        .export_json()
        .expect("showcase clip reel must serialize cleanly");
    let largest_swing = history.largest_swing();

    SpectatorBroadcastReport {
        delay_ticks,
        redaction_gate_verified,
        caster_reveal_verified,
        zero_live_leak_verified,
        frames_rendered,
        sample_redacted_frame,
        sample_caster_frame,
        win_prob_history: history,
        largest_swing,
        clip_reel: reel,
        exported_reel_json,
    }
}
