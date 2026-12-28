#![forbid(unsafe_code)]

use ef_draft_sealed_engine::{
    DraftRingGuard, PassDirection, PodConservationError, move_sealed_card_pure,
    pass_target_seat_pure, step_draft_pick_pure, try_run_draft_sealed_showcase,
    validate_sealed_pool_counts_pure,
};

#[test]
fn g144_draft_ring_conservation_and_sealed_pool_guards() {
    assert_eq!(pass_target_seat_pure(0, 0, PassDirection::Left), 0);
    assert_eq!(pass_target_seat_pure(7, 8, PassDirection::Left), 0);
    assert_eq!(pass_target_seat_pure(0, 8, PassDirection::Right), 7);

    let (rem, picked, ok) = step_draft_pick_pure(10, 2, 12);
    assert!(ok);
    assert_eq!(rem, 9);
    assert_eq!(picked, 3);
    assert!(!step_draft_pick_pure(0, 12, 12).2);
    assert!(!step_draft_pick_pure(u32::MAX, 1, 10).2);

    assert_eq!(
        DraftRingGuard::from_packs(1, vec![vec![1, 2], vec![2, 3]]),
        Err(PodConservationError::DuplicatePick { card_id: 2 })
    );
    let mut ring = DraftRingGuard::from_packs(1, vec![vec![10, 11], vec![20, 21]]).expect("ring");
    assert_eq!(
        ring.pick_card(5, 10),
        Err(PodConservationError::SeatOutOfBounds {
            seat: 5,
            seat_count: 2
        })
    );
    ring.pick_card(0, 10).expect("pick 10");
    assert_eq!(
        ring.pick_card(0, 10),
        Err(PodConservationError::DuplicatePick { card_id: 10 })
    );

    let counts = validate_sealed_pool_counts_pure(90, 40, 50);
    assert!(counts.valid);
    let moved = move_sealed_card_pure(40, 50, 2, 0);
    assert!(moved.valid);
    assert_eq!(moved.maindeck, 42);
    assert_eq!(moved.sideboard, 48);
    assert_eq!(moved.total_opened, 90);
    let bad = move_sealed_card_pure(40, 50, 0, 1);
    assert!(!bad.valid);

    let s1 = try_run_draft_sealed_showcase().expect("showcase 1");
    let s2 = try_run_draft_sealed_showcase().expect("showcase 2");
    assert_eq!(s1, s2);
}
