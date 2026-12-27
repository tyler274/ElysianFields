use ef_mtg_subgames::subgame::SubgameLossPenalty;
use ef_mtg_subgames::subgame_stack_depth_and_return_bounds::{
    BoundedSubgameReturnStack, HARD_SUBGAME_DEPTH_CAP, OwnedCardSlot,
    SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT, SubgameStackBoundsError, can_push_subgame_pure,
    resolve_parent_life_after_subgame_pure, try_pop_subgame_pure, verify_ownership_restoration,
};

#[test]
fn subgame_stack_enforces_depth_caps_and_parent_checksum_restore() {
    assert_eq!(SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        can_push_subgame_pure(0, 0),
        Err(SubgameStackBoundsError::InvalidDepthCap { cap: 0 })
    );
    assert_eq!(
        can_push_subgame_pure(0, HARD_SUBGAME_DEPTH_CAP + 1),
        Err(SubgameStackBoundsError::InvalidDepthCap {
            cap: HARD_SUBGAME_DEPTH_CAP + 1,
        })
    );
    assert_eq!(
        try_pop_subgame_pure(0, 1, 1, 0, 0),
        Err(SubgameStackBoundsError::EmptySubgameStack)
    );

    let mut stack = BoundedSubgameReturnStack::new(2).expect("valid depth cap");
    assert_eq!(
        stack
            .push_subgame(0x1111, 2, SubgameLossPenalty::HalveLifeRoundedUp)
            .expect("depth 1"),
        1
    );
    assert_eq!(
        stack
            .push_subgame(0x2222, 2, SubgameLossPenalty::FixedLifeLoss(5))
            .expect("depth 2"),
        2
    );
    assert_eq!(
        stack.push_subgame(0x3333, 2, SubgameLossPenalty::None),
        Err(SubgameStackBoundsError::DepthLimitReached { current: 2, cap: 2 })
    );

    let before = [
        OwnedCardSlot {
            card_id: 10,
            owner_seat: 0,
        },
        OwnedCardSlot {
            card_id: 20,
            owner_seat: 1,
        },
    ];
    let bad_checksum = stack.pop_and_restore(0xDEAD, &before, &before, false);
    assert_eq!(
        bad_checksum,
        Err(SubgameStackBoundsError::ParentChecksumMismatch {
            expected: 0x2222,
            actual: 0xDEAD,
        })
    );

    let popped_concede = stack
        .pop_and_restore(0x2222, &before, &before, true)
        .expect("clean concession restore");
    assert_eq!(popped_concede.depth, 2);
    assert!(popped_concede.ended_by_concession);
    assert_eq!(stack.depth(), 1);
}

#[test]
fn ownership_restoration_and_cr727_life_penalty_guards() {
    let before = [
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 0,
        },
        OwnedCardSlot {
            card_id: 2,
            owner_seat: 1,
        },
    ];
    let swapped = [
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 1,
        },
        OwnedCardSlot {
            card_id: 2,
            owner_seat: 0,
        },
    ];
    let duplicate = [
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 0,
        },
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 0,
        },
    ];

    assert_eq!(verify_ownership_restoration(&before, &before), Ok(2));
    assert_eq!(
        verify_ownership_restoration(&before, &swapped),
        Err(SubgameStackBoundsError::OwnershipMismatch {
            card_id: 1,
            expected_owner: 0,
            actual_owner: Some(1),
        })
    );
    assert_eq!(
        verify_ownership_restoration(&before, &duplicate),
        Err(SubgameStackBoundsError::DuplicateCardId { card_id: 1 })
    );

    assert_eq!(
        resolve_parent_life_after_subgame_pure(21, SubgameLossPenalty::HalveLifeRoundedUp, false),
        21
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(21, SubgameLossPenalty::HalveLifeRoundedUp, true),
        10
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(15, SubgameLossPenalty::FixedLifeLoss(5), true),
        10
    );
}
