//! Regression tests from the ef-live-match-spectator-hud deep audit.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_live_match_spectator_hud::{
    BroadcastAccessMode, BroadcastSpectatorHud, DeckCardCategory, DecklistEntry, DelayBufferError,
    HighlightKind, ODDS_SCALE_BPS, SeatWinProbInput, SeatZoneState, SpectatorHudError,
    build_decklist_sidebar, compute_top_deck_odds, hypergeometric_at_least_one_bps,
};

fn seat(seat_id: u8) -> SeatWinProbInput {
    SeatWinProbInput {
        seat_id,
        display_name: format!("P{seat_id}"),
        life: 40,
        board_power: 2,
        board_toughness: 2,
        hand_count: 7,
        open_mana: 2,
        commander_damage_taken: 0,
        poison_counters: 0,
        is_monarch: false,
        has_initiative: false,
    }
}

#[test]
fn jump_to_bookmark_uses_authoritative_tick_after_ring_eviction() {
    let mut hud = BroadcastSpectatorHud::new("audit-bm", 0, 2).expect("valid hud");
    hud.ingest_frame(10, 1, 10, 1, vec![seat(1)], BTreeMap::new(), None)
        .expect("frame 10");
    hud.ingest_frame(20, 2, 20, 1, vec![seat(1)], BTreeMap::new(), None)
        .expect("frame 20");
    hud.add_bookmark(
        "bm-10",
        10,
        1,
        10,
        HighlightKind::CommanderCast,
        "early play",
        1,
    )
    .expect("bookmark 10");
    hud.add_bookmark("bm-20", 20, 2, 20, HighlightKind::BoardWipe, "mid play", 1)
        .expect("bookmark 20");

    // Pushing tick 30 evicts tick 10 and shifts tick 20 from index 1 to index 0.
    hud.ingest_frame(30, 3, 30, 1, vec![seat(1)], BTreeMap::new(), None)
        .expect("frame 30");

    let evicted = hud.jump_to_bookmark("bm-10", BroadcastAccessMode::Replay);
    assert!(matches!(
        evicted,
        Err(SpectatorHudError::Delay(DelayBufferError::FrameNotFound {
            requested_tick: 10
        }))
    ));

    let shifted = hud
        .jump_to_bookmark("bm-20", BroadcastAccessMode::Replay)
        .expect("must still find tick 20");
    assert_eq!(shifted.tick, 20);
}

#[test]
fn odds_and_sidebar_saturate_on_extreme_decklist_counts() {
    let deck = vec![
        DecklistEntry {
            card_name: "HugeCard".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: u32::MAX,
        },
        DecklistEntry {
            card_name: "HugeCard".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 10,
        },
    ];
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("A".to_owned(), u32::MAX), ("B".to_owned(), 5)]),
        private_hand: BTreeMap::new(),
        hand_count: 0,
    };
    assert_eq!(zones.total_public_revealed(), u32::MAX);

    let ticker = compute_top_deck_odds(1, &deck, &zones, 1, &[], false);
    assert_eq!(ticker.unseen_pool_size, u32::MAX);

    let sidebar = build_decklist_sidebar(
        1,
        &deck,
        &zones,
        ef_live_match_spectator_hud::DecklistRedactionMode::RedactedPublic,
    );
    assert_eq!(sidebar.total_registered, u32::MAX);

    assert_eq!(
        hypergeometric_at_least_one_bps(u32::MAX, u32::MAX / 2, 100),
        ODDS_SCALE_BPS
    );
}
