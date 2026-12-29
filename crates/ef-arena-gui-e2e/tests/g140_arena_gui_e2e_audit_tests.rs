#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-arena-gui-e2e`.
//!
//! Covers:
//! - `project_table_view` handles an empty `seats` slice without panicking.
//! - `player_to_wire_seat` saturates `PlayerId` values above `u8::MAX + 1`.
//! - `LoopbackPodHarness::start` rejects zero `max_payload_bytes` and zero `timeout`.
//! - `project_match_summary` saturates cumulative commander damage without `u16` overflow.

use std::collections::BTreeMap;
use std::time::Duration;

use ef_arena_gui_e2e::{
    E2eError, HarnessConfig, LoopbackPodHarness, player_to_wire_seat, project_match_summary,
    project_table_view,
};
use ef_commander_live_session::{
    CombatView, CommanderDamageEntry, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole,
    SessionPhase,
};
use ef_mtg_rules::{ManaPool, ObjectId, Phase, PlayerId, PlayerStatus};

fn empty_snapshot() -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer: PlayerId(1),
        session_phase: SessionPhase::ActiveGame,
        turn_number: 3,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(1),
        priority_player: Some(PlayerId(1)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 0,
        seats: Vec::new(),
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
fn project_table_view_handles_empty_seats_without_panic() {
    let snap = empty_snapshot();
    let view = project_table_view(&snap);
    assert_eq!(view.turn_number, 3);
    assert_eq!(view.active_seat, 0);
    assert_eq!(view.local_player.seat, 0);
    assert!(view.opponents.is_empty());
}

#[test]
fn player_to_wire_seat_saturates_large_ids() {
    assert_eq!(player_to_wire_seat(PlayerId(0)), 0);
    assert_eq!(player_to_wire_seat(PlayerId(1)), 0);
    assert_eq!(player_to_wire_seat(PlayerId(4)), 3);
    assert_eq!(player_to_wire_seat(PlayerId(u32::MAX)), u8::MAX);
}

#[test]
fn harness_rejects_zero_payload_cap_and_zero_timeout() {
    let mut zero_cap = HarnessConfig::four_humans(1);
    zero_cap.max_payload_bytes = 0;
    assert!(matches!(
        LoopbackPodHarness::start(zero_cap),
        Err(E2eError::InvalidConfig(_))
    ));

    let mut zero_timeout = HarnessConfig::four_humans(1);
    zero_timeout.timeout = Duration::ZERO;
    assert!(matches!(
        LoopbackPodHarness::start(zero_timeout),
        Err(E2eError::InvalidConfig(_))
    ));
}

#[test]
fn project_match_summary_saturates_commander_damage_sum() {
    let mut commander_tax = BTreeMap::new();
    commander_tax.insert("10".to_owned(), 0);
    let mut snap = empty_snapshot();
    snap.seats.push(PublicSeatView {
        player: PlayerId(1),
        display_name: "Alice".to_owned(),
        role: SeatRole::Human,
        deck_id: DeckId::AstralExpress,
        life: 40,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 0,
        library_count: 0,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: Vec::new(),
        command_zone: Vec::new(),
        commander_tax,
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    });
    snap.commander_damage_entries = vec![
        CommanderDamageEntry {
            commander_object_id: ObjectId(10),
            defender: PlayerId(2),
            damage: u32::MAX,
        },
        CommanderDamageEntry {
            commander_object_id: ObjectId(10),
            defender: PlayerId(3),
            damage: u32::MAX,
        },
    ];
    let summary = project_match_summary(&snap, Some(PlayerId(1)));
    assert_eq!(summary.standings[0].commander_damage_dealt, u16::MAX);
    assert_eq!(summary.standings[0].rank, 1);
}
