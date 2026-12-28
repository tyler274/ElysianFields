#![forbid(unsafe_code)]
//! QA tests for 8-player pod pack rotation, card-pool conservation,
//! duplicate/out-of-range pick rejection, sealed deckbuilding pool validation,
//! and deterministic draft digests in `ef-draft-sealed-engine`.

use ef_draft_sealed_engine::{
    DEFAULT_DRAFT_SEATS, DraftRingGuard, PassDirection, PodConservationError, SEALED_MIN_DECK_SIZE,
    SealedPoolGuard, pass_target_seat_pure, step_draft_pick_pure, try_run_draft_sealed_showcase,
    validate_sealed_pool_counts_pure,
};

#[test]
fn pod_pack_rotation_lrl_duplicate_and_out_of_range_pick_rejection() {
    // 8-seat L-R-L pass bijection check.
    for round in 0..3 {
        let dir = PassDirection::for_round(round);
        let expected = match round {
            0 | 2 => PassDirection::Left,
            _ => PassDirection::Right,
        };
        assert_eq!(dir, expected);
        for seat in 0..DEFAULT_DRAFT_SEATS {
            let next = pass_target_seat_pure(seat, DEFAULT_DRAFT_SEATS, dir);
            assert!(next < DEFAULT_DRAFT_SEATS);
            let back = pass_target_seat_pure(
                next,
                DEFAULT_DRAFT_SEATS,
                match dir {
                    PassDirection::Left => PassDirection::Right,
                    PassDirection::Right => PassDirection::Left,
                },
            );
            assert_eq!(back, seat);
        }
    }
    assert_eq!(pass_target_seat_pure(5, 0, PassDirection::Left), 0);

    // Reject duplicate card IDs across packs at creation.
    let dup_packs = vec![vec![1, 2], vec![2, 3]];
    assert_eq!(
        DraftRingGuard::from_packs(0, dup_packs),
        Err(PodConservationError::DuplicatePick { card_id: 2 })
    );

    // Build valid 8-seat ring with 2 cards per pack and test errors + conservation.
    let packs: Vec<Vec<u32>> = (0..DEFAULT_DRAFT_SEATS)
        .map(|s| {
            let base = u32::try_from(s * 10 + 1).expect("small id");
            vec![base, base + 1]
        })
        .collect();
    let mut ring = DraftRingGuard::from_packs(0, packs).expect("valid ring");
    assert!(ring.is_conserved());

    // Out-of-bounds seat and wrong-pack card fail closed.
    assert!(matches!(
        ring.pick_card(DEFAULT_DRAFT_SEATS, 1),
        Err(PodConservationError::SeatOutOfBounds { .. })
    ));
    assert_eq!(
        ring.pick_card(0, 11),
        Err(PodConservationError::CardNotInPack {
            seat: 0,
            card_id: 11,
        })
    );

    // Pick 1 card per seat, verify duplicate rejection, rotate, and reject premature next round.
    for s in 0..DEFAULT_DRAFT_SEATS {
        let cid = u32::try_from(s * 10 + 1).expect("small id");
        ring.pick_card(s, cid).expect("first pick ok");
        assert!(ring.is_conserved());
    }
    assert_eq!(
        ring.pick_card(0, 1),
        Err(PodConservationError::DuplicatePick { card_id: 1 })
    );
    assert!(matches!(
        ring.open_next_round(vec![vec![99]; DEFAULT_DRAFT_SEATS]),
        Err(PodConservationError::UnpickedCardsRemaining { remaining: 8 })
    ));
    assert_eq!(ring.rotate_packs(), PassDirection::Left);
    assert!(ring.is_conserved());

    // Pure counter conservation check rejects overflow and empty-pack picks.
    assert_eq!(step_draft_pick_pure(10, 5, 15), (9, 6, true));
    assert_eq!(step_draft_pick_pure(0, 15, 15), (0, 15, false));
    assert_eq!(
        step_draft_pick_pure(u32::MAX, 1, u32::MAX),
        (u32::MAX, 1, false)
    );
}

#[test]
fn sealed_pool_conservation_and_showcase_determinism() {
    let main: Vec<u32> = (1..=40).collect();
    let side: Vec<u32> = (41..=90).collect();
    let mut guard = SealedPoolGuard::new(main, side).expect("valid 90-card pool");
    assert!(guard.verify().is_ok());

    // Reject duplicate card at creation (with legal 40-card maindeck so dup check runs).
    let dup_main: Vec<u32> = (1..=40).collect();
    assert_eq!(
        SealedPoolGuard::new(dup_main, vec![2, 50]),
        Err(PodConservationError::DuplicateSealedCard { card_id: 2 })
    );
    assert_eq!(
        SealedPoolGuard::new(vec![1, 2], vec![2, 3]),
        Err(PodConservationError::DeckBelowMinimum {
            maindeck: 2,
            min_deck: SEALED_MIN_DECK_SIZE,
        })
    );

    // Moving out of a 40-card maindeck fails closed immediately and leaves state intact.
    assert_eq!(
        guard.move_to_side(1),
        Err(PodConservationError::DeckBelowMinimum {
            maindeck: 39,
            min_deck: SEALED_MIN_DECK_SIZE,
        })
    );
    assert!(guard.verify().is_ok());
    // Move absent card fails closed.
    assert_eq!(
        guard.move_to_main(999),
        Err(PodConservationError::CardNotInSealedZone { card_id: 999 })
    );
    // Move side -> main (40 -> 41) then main -> side (41 -> 40) preserves conservation.
    guard.move_to_main(41).expect("move 41 to main");
    guard.move_to_side(1).expect("move 1 to side");
    assert!(guard.verify().is_ok());

    assert!(validate_sealed_pool_counts_pure(90, 40, 50).valid);
    assert!(!validate_sealed_pool_counts_pure(90, 39, 51).valid);
    assert!(!validate_sealed_pool_counts_pure(89, 40, 50).valid);
    assert!(!validate_sealed_pool_counts_pure(u32::MAX, u32::MAX, 1).valid);

    // Deterministic showcase digests across repeated runs.
    let a = try_run_draft_sealed_showcase().expect("showcase a");
    let b = try_run_draft_sealed_showcase().expect("showcase b");
    assert_eq!(a, b);
    assert_eq!(a.total_pod_cards, 360);
    assert_eq!(a.draft_pick_count, 360);
    assert_eq!(a.unique_uid_count, 360);
    assert_eq!(a.duplicate_uid_count, 0);
    assert!(a.draft_all_seats_legal);
    assert!(a.sealed_deck_legal);
}
