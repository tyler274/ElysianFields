//! Focused audit and regression tests for `ef_arena_bevy_gui::adapter`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use ef_arena_bevy_gui::{
    LiveSessionPodHandler, SharedLiveSessionPodHandler, card_view_to_gui,
    dedicated_room_summary_to_ux, project_match_summary, project_snapshot_to_gui_view, seat_id,
    seat_u8,
};
use ef_arena_gui_state::{CardZone, LegalityStatus};
use ef_commander_dedicated_server::{RoomId, RoomStatus, RoomSummary};
use ef_commander_live_session::{
    CardView, CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionLogEntry,
    SessionPhase,
};
use ef_commander_tcp_net::PodCommandHandler;
use ef_format_ruleset_engine::FormatId;
use ef_mtg_rules::{
    CardDefId, CardKind, CommanderStatus, LossReason, ManaCost, ManaPool, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};

fn empty_seat_view(pid: PlayerId, name: &str, status: PlayerStatus, life: i32) -> PublicSeatView {
    PublicSeatView {
        player: pid,
        display_name: name.to_owned(),
        role: SeatRole::Human,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status,
        hand_count: 0,
        library_count: 0,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: Vec::new(),
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

fn minimal_snapshot(
    phase: SessionPhase,
    winner: Option<PlayerId>,
    seats: Vec<PublicSeatView>,
) -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer: PlayerId(1),
        session_phase: phase,
        turn_number: 5,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: Some(PlayerId(1)),
        winner,
        viewer_hand: Vec::new(),
        viewer_library_count: 0,
        seats,
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

#[test]
fn seat_u8_saturates_instead_of_aliasing_seat_zero() {
    assert_eq!(seat_u8(PlayerId(0)), 0);
    assert_eq!(seat_u8(PlayerId(1)), 0);
    assert_eq!(seat_u8(PlayerId(4)), 3);
    assert_eq!(seat_u8(PlayerId(256)), u8::MAX);
    assert_eq!(seat_u8(PlayerId(257)), u8::MAX);
    assert_eq!(seat_u8(PlayerId(u32::MAX)), u8::MAX);
    assert_eq!(seat_id(0), PlayerId(1));
    assert_eq!(seat_id(u8::MAX), PlayerId(256));
}

#[test]
fn card_view_to_gui_saturates_oversized_counters_without_negative_wrap() {
    let card = CardView {
        object_id: ObjectId(42),
        card_def_id: CardDefId("hsr:test_card".to_owned()),
        name: "Test Vanguard".to_owned(),
        kind: CardKind::Creature,
        owner: PlayerId(1),
        controller: PlayerId(1),
        mana_cost: ManaCost { symbols: vec![] },
        power_toughness: Some((2, 2)),
        timing: SpellTiming::Sorcery,
        keywords: BTreeSet::new(),
        mana_production: vec![],
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        commander_status: CommanderStatus::Standard,
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        plus_one_counters: u32::MAX,
        marked_damage: i32::MAX as u32 + 10,
    };
    let empty = BTreeSet::new();
    let gui = card_view_to_gui(
        &card,
        CardZone::Battlefield,
        0,
        LegalityStatus::NotPlayable,
        &empty,
        &empty,
    );
    assert_eq!(gui.counters.get("+1/+1"), Some(&i32::MAX));
    assert_eq!(gui.counters.get("Damage"), Some(&i32::MAX));
}

#[test]
fn max_u8_seats_and_empty_snapshot_do_not_overflow() {
    let mut snap = minimal_snapshot(SessionPhase::ActiveGame, None, Vec::new());
    snap.recent_log.push(SessionLogEntry {
        sequence: 1,
        turn_number: 1,
        phase: Phase::PrecombatMain,
        actor: PlayerId(u32::MAX),
        summary: "edge".to_owned(),
    });
    let view = project_snapshot_to_gui_view(&snap, u8::MAX);
    assert_eq!(view.local_player.player_name, "Player 256");
    assert_eq!(view.action_log_entries, vec!["T1 [P256]: edge".to_owned()]);

    let room = RoomSummary {
        room_id: RoomId("room-1".to_owned()),
        name: "Edge Room".to_owned(),
        format: FormatId::Commander,
        rule0_summary: Vec::new(),
        occupied_seats: usize::MAX,
        max_seats: 4,
        spectator_count: usize::MAX,
        has_password: false,
        allow_spectators: true,
        admin_seat: Some(u8::MAX),
        chess_clock_secs: u64::MAX,
        status: RoomStatus::Lobby,
        effective_ruleset_hash: 0,
        replay_recorded_commands: 0,
    };
    let ux = dedicated_room_summary_to_ux(&room);
    assert_eq!(ux.host_name, "Seat 256");
    assert_eq!(ux.seated_count, u8::MAX);
    assert_eq!(ux.spectator_count, u16::MAX);
    assert_eq!(ux.chess_clock_secs, u32::MAX);
}

#[test]
fn draw_match_summary_reports_draw_instead_of_seat_zero_name() {
    let seats = vec![
        empty_seat_view(
            PlayerId(1),
            "SeatZeroName",
            PlayerStatus::Lost(LossReason::Conceded),
            0,
        ),
        empty_seat_view(
            PlayerId(2),
            "SeatOneName",
            PlayerStatus::Lost(LossReason::Conceded),
            10,
        ),
    ];
    let snap = minimal_snapshot(SessionPhase::GameOver { winner: None }, None, seats);
    let summary = project_match_summary(&snap).expect("game over produces summary");
    assert_eq!(summary.winner_name, "Draw");
    assert_eq!(summary.reason, "All Seats Eliminated (Draw)");
    // Higher remaining life sorts ahead when there is no winner.
    assert_eq!(summary.standings[0].seat, 1);
}

#[test]
fn poisoned_shared_handler_returns_valid_json_error_and_leave_clears_custom_deck() {
    let shared = SharedLiveSessionPodHandler(Arc::new(Mutex::new(
        LiveSessionPodHandler::new_with_defaults(4, 1),
    )));
    let cloned = shared.clone();
    let _ = std::thread::spawn(move || {
        let _guard = cloned.0.lock().expect("lock");
        panic!("intentional poison");
    })
    .join();

    let raw = shared.snapshot_json_for_seat(2);
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid error JSON");
    assert_eq!(parsed["viewer_seat"], 2);
    assert!(
        parsed["error"]
            .as_str()
            .is_some_and(|s| s.contains("poisoned"))
    );

    // Non-bot leave removes any stored custom deck slot.
    let mut handler = LiveSessionPodHandler::new_with_defaults(4, 1);
    handler
        .on_join(0, "Host".to_owned(), "astral-express".to_owned())
        .expect("join 0");
    handler
        .on_join(1, "Guest".to_owned(), "belobog-bastion".to_owned())
        .expect("join 1");
    handler.on_leave(1);
    assert!(handler.custom_deck_for_seat(1).is_none());
    assert_eq!(handler.lobby_snapshot().seats.len(), 1);
}
