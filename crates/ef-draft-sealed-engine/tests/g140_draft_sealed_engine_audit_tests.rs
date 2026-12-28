#![forbid(unsafe_code)]
//! Regression tests for `ef-draft-sealed-engine` atomicity, pass direction,
//! timer/pick bounds, and overflow-safe sealed basic-land calculations.

use ef_draft_sealed_engine::{
    BasicLandSuggestion, CardPool, CommanderBotProfile, CommanderDraftEngine, CommanderDraftFormat,
    DraftEngineError, DraftRingGuard, PassDirection, PickTimerState, pass_target_seat_pure,
    suggest_basic_lands,
};

#[test]
fn commander_apply_turn_picks_is_atomic_when_later_seat_has_missing_uid() {
    let pool = CardPool::from_hsr_combined();
    let profiles = [CommanderBotProfile::CommanderFirst; 4];
    let mut engine = CommanderDraftEngine::new(
        &pool,
        CommanderDraftFormat::CommanderDraft20Card2Pick,
        0xD4AF_A701,
        &profiles,
    )
    .expect("commander draft pod should build");

    let initial_pack_lens: Vec<usize> = engine
        .seats
        .iter()
        .map(|s| s.active_pack.as_ref().expect("pack present").len())
        .collect();
    let mut bad_picks: Vec<Vec<u64>> = (0..4)
        .map(|seat| {
            engine
                .recommend_picks_for_seat(seat)
                .expect("recs")
                .into_iter()
                .take(2)
                .map(|r| r.card_uid)
                .collect()
        })
        .collect();
    bad_picks[2][1] = u64::MAX;

    let err = engine
        .apply_turn_picks(&bad_picks)
        .expect_err("missing uid in seat 2 must fail");
    assert!(matches!(
        err,
        DraftEngineError::CardUidNotInPack {
            seat: 2,
            card_uid: u64::MAX
        }
    ));

    // All 4 seats must remain completely unmutated after the rejected turn.
    assert_eq!(engine.pick_log.len(), 0);
    assert_eq!(engine.turn_in_round, 0);
    for (seat_idx, seat) in engine.seats.iter().enumerate() {
        assert_eq!(seat.drafted_cards.len(), 0);
        assert_eq!(seat.locked_commanders.len(), 0);
        assert_eq!(
            seat.active_pack.as_ref().expect("pack intact").len(),
            initial_pack_lens[seat_idx]
        );
    }
}

#[test]
fn draft_ring_pass_direction_and_timer_bounds_hold() {
    assert_eq!(PassDirection::for_round(0), PassDirection::Left);
    assert_eq!(PassDirection::for_round(1), PassDirection::Right);
    assert_eq!(PassDirection::for_round(2), PassDirection::Left);
    assert_eq!(pass_target_seat_pure(7, 8, PassDirection::Left), 0);
    assert_eq!(pass_target_seat_pure(0, 8, PassDirection::Right), 7);
    assert_eq!(pass_target_seat_pure(0, 0, PassDirection::Left), 0);

    let mut timer = PickTimerState::new(30);
    assert!(!timer.tick(10));
    assert_eq!(timer.seconds_remaining, 20);
    assert!(timer.tick(u32::MAX));
    assert_eq!(timer.seconds_remaining, 0);
    timer.reset();
    assert_eq!(timer.seconds_remaining, 30);
    assert!(!timer.timed_out);

    let guard = DraftRingGuard::from_packs(0, vec![vec![1, 2], vec![3, 4]]).expect("valid ring");
    assert!(guard.is_conserved());
    let dup = DraftRingGuard::from_packs(0, vec![vec![1, 2], vec![2, 3]]);
    assert!(dup.is_err());
}

#[test]
fn suggest_basic_lands_and_total_are_exact_and_saturating() {
    let empty: Vec<&ef_draft_sealed_engine::DraftCardTemplate> = Vec::new();
    let basics = suggest_basic_lands(&empty, 40);
    assert_eq!(basics.total(), 40);

    let max_basics = BasicLandSuggestion {
        plains: u32::MAX,
        island: 10,
        swamp: 0,
        mountain: 0,
        forest: 0,
    };
    assert_eq!(max_basics.total(), u32::MAX);
}
