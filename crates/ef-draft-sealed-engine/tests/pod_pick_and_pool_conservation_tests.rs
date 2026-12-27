//! Integration tests for
//! `ef_draft_sealed_engine::pod_pick_and_pool_conservation`.

use ef_draft_sealed_engine::{
    DEFAULT_DRAFT_SEATS, DraftRingGuard, POD_POOL_CONSERVATION_KANI_HARNESS_COUNT, PassDirection,
    PodConservationError, SEALED_MIN_DECK_SIZE, SealedPoolGuard, move_sealed_card_pure,
    pass_target_seat_pure, step_draft_pick_pure, validate_sealed_pool_counts_pure,
};

#[test]
fn eight_seat_lrl_draft_ring_conserves_all_packs_and_blocks_duplicates() {
    assert_eq!(POD_POOL_CONSERVATION_KANI_HARNESS_COUNT, 2);
    assert_eq!(DEFAULT_DRAFT_SEATS, 8);

    // Build 8 packs of 3 cards each (24 cards for round 0).
    let mut next_id = 1u32;
    let mut make_round_packs = || -> Vec<Vec<u32>> {
        (0..DEFAULT_DRAFT_SEATS)
            .map(|_| {
                let pack: Vec<u32> = (0..3)
                    .map(|_| {
                        let id = next_id;
                        next_id += 1;
                        id
                    })
                    .collect();
                pack
            })
            .collect()
    };

    let mut ring = DraftRingGuard::from_packs(0, make_round_packs()).unwrap();
    assert_eq!(ring.current_direction(), PassDirection::Left);

    // Duplicate pick attempt across pod fails closed.
    let first_card = ring.active_packs[0][0];
    ring.pick_card(0, first_card).unwrap();
    assert!(matches!(
        ring.pick_card(1, first_card),
        Err(PodConservationError::DuplicatePick { card_id }) if card_id == first_card
    ));
    for seat in 1..DEFAULT_DRAFT_SEATS {
        let card = ring.active_packs[seat][0];
        ring.pick_card(seat, card).unwrap();
    }
    assert_eq!(ring.rotate_packs(), PassDirection::Left);
    assert!(ring.is_conserved());

    // Finish round 0.
    while ring.active_packs.iter().any(|p| !p.is_empty()) {
        for seat in 0..DEFAULT_DRAFT_SEATS {
            if let Some(&card) = ring.active_packs[seat].first() {
                ring.pick_card(seat, card).unwrap();
            }
        }
        let _ = ring.rotate_packs();
    }
    assert!(ring.is_conserved());

    // Round 1 passes Right; opening next round with unpicked cards fails closed.
    ring.open_next_round(make_round_packs()).unwrap();
    assert_eq!(ring.current_direction(), PassDirection::Right);
    assert_eq!(pass_target_seat_pure(0, 8, PassDirection::Right), 7);
    assert_eq!(pass_target_seat_pure(7, 8, PassDirection::Left), 0);
    assert!(matches!(
        ring.open_next_round(make_round_packs()),
        Err(PodConservationError::UnpickedCardsRemaining { remaining: 24 })
    ));

    // Finish round 1, then open Round 2 passing Left.
    while ring.active_packs.iter().any(|p| !p.is_empty()) {
        for seat in 0..DEFAULT_DRAFT_SEATS {
            if let Some(&card) = ring.active_packs[seat].first() {
                ring.pick_card(seat, card).unwrap();
            }
        }
        let _ = ring.rotate_packs();
    }
    ring.open_next_round(make_round_packs()).unwrap();
    assert_eq!(ring.current_direction(), PassDirection::Left);
    assert!(ring.is_conserved());

    let (np, pk, ok) = step_draft_pick_pure(120, 240, 360);
    assert!(ok);
    assert_eq!(np, 119);
    assert_eq!(pk, 241);
    assert!(!step_draft_pick_pure(0, 360, 360).2);
}

#[test]
fn sealed_pool_enforces_40_card_minimum_and_exact_conservation() {
    assert_eq!(SEALED_MIN_DECK_SIZE, 40);

    let ok = validate_sealed_pool_counts_pure(90, 40, 50);
    assert!(ok.valid);
    assert!(!validate_sealed_pool_counts_pure(90, 39, 51).valid);
    assert!(!validate_sealed_pool_counts_pure(90, 40, 49).valid);

    let moved = move_sealed_card_pure(42, 48, 1, 2);
    assert!(moved.valid);
    assert_eq!(moved.maindeck, 41);
    assert_eq!(moved.sideboard, 49);
    assert_eq!(moved.total_opened, 90);
    assert!(!move_sealed_card_pure(40, 50, 0, 1).valid);

    let main: Vec<u32> = (1..=40).collect();
    let side: Vec<u32> = (41..=90).collect();
    let mut guard = SealedPoolGuard::new(main, side).unwrap();
    assert!(matches!(
        guard.move_to_side(1),
        Err(PodConservationError::DeckBelowMinimum { .. })
    ));

    guard.move_to_main(41).unwrap();
    assert_eq!(guard.maindeck_ids.len(), 41);
    assert_eq!(guard.sideboard_ids.len(), 49);
    guard.move_to_side(1).unwrap();
    assert_eq!(guard.maindeck_ids.len(), 40);
    assert_eq!(guard.sideboard_ids.len(), 50);
    assert!(guard.verify().is_ok());

    assert!(matches!(
        SealedPoolGuard::new((1..=39).collect(), (40..=90).collect()),
        Err(PodConservationError::DeckBelowMinimum { .. })
    ));
}
