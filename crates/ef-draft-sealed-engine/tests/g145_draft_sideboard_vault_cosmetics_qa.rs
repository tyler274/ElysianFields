//! G145.18 QA suite for `ef-draft-sealed-engine`:
//! - Draft ring seating bounds, L-R-L passing, duplicate rejection, and pack conservation
//! - Deterministic seeded draft/sealed replay digest parity

#![forbid(unsafe_code)]

use ef_draft_sealed_engine::{
    DraftRingGuard, PassDirection, PodConservationError, pass_target_seat_pure,
    step_draft_pick_pure, try_run_draft_sealed_showcase, validate_sealed_pool_counts_pure,
};

#[test]
fn draft_ring_enforces_seat_bounds_no_duplicates_and_conservation() {
    let packs = vec![vec![1, 2], vec![3, 4], vec![5, 6]];
    let mut ring = DraftRingGuard::from_packs(0, packs).expect("valid ring");
    assert_eq!(ring.current_direction(), PassDirection::Left);

    assert!(matches!(
        ring.pick_card(99, 1),
        Err(PodConservationError::SeatOutOfBounds {
            seat: 99,
            seat_count: 3
        })
    ));
    assert!(matches!(
        ring.pick_card(0, 999),
        Err(PodConservationError::CardNotInPack {
            seat: 0,
            card_id: 999
        })
    ));

    ring.pick_card(0, 1).expect("pick 1");
    assert!(matches!(
        ring.pick_card(1, 1),
        Err(PodConservationError::DuplicatePick { card_id: 1 })
    ));

    assert_eq!(pass_target_seat_pure(0, 8, PassDirection::Left), 1);
    assert_eq!(pass_target_seat_pure(0, 8, PassDirection::Right), 7);
    assert_eq!(pass_target_seat_pure(0, 0, PassDirection::Left), 0);
    assert_eq!(step_draft_pick_pure(10, 5, 15), (9, 6, true));
    assert_eq!(step_draft_pick_pure(0, 15, 15), (0, 15, false));
    assert_eq!(step_draft_pick_pure(u32::MAX, 1, 15), (u32::MAX, 1, false));

    let dir = ring.rotate_packs();
    assert_eq!(dir, PassDirection::Left);
    assert!(
        ring.active_packs[1].contains(&2),
        "seat 0 remaining pack rotated left to seat 1"
    );

    let dup_init = DraftRingGuard::from_packs(0, vec![vec![10, 11], vec![11, 12]]);
    assert!(matches!(
        dup_init,
        Err(PodConservationError::DuplicatePick { card_id: 11 })
    ));

    let sealed_ok = validate_sealed_pool_counts_pure(90, 40, 50);
    assert!(sealed_ok.valid);
    let sealed_bad = validate_sealed_pool_counts_pure(90, 39, 51);
    assert!(!sealed_bad.valid);
}

#[test]
fn draft_sealed_showcase_is_deterministic_and_conserved() {
    let r1 = try_run_draft_sealed_showcase().expect("showcase 1");
    let r2 = try_run_draft_sealed_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
    assert_eq!(r1.draft_pick_count, r1.total_pod_cards);
    assert_eq!(r1.duplicate_uid_count, 0);
    assert!(r1.draft_all_seats_legal);
    assert!(r1.sealed_deck_legal);
    assert!(r1.sealed_pool_size >= 84);
}
