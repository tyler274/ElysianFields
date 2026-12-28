#![forbid(unsafe_code)]

//! G143 QA verifying CR 727 subgame nesting depth caps, parent-game state
//! return verification, life-loss penalty isolation, and bijective ownership restoration.

use ef_mtg_subgames::{
    DEFAULT_SUBGAME_DEPTH_CAP, HARD_SUBGAME_DEPTH_CAP, OwnedCardSlot, SubgameLossPenalty,
    SubgameStackBoundsError, can_push_subgame_pure, resolve_parent_life_after_subgame_pure,
    try_pop_subgame_pure, verify_ownership_restoration, verify_ownership_restoration_pair_pure,
};

#[test]
fn subgame_depth_caps_and_unwind_checksum_guards_fail_closed() {
    assert_eq!(can_push_subgame_pure(0, DEFAULT_SUBGAME_DEPTH_CAP), Ok(1));
    assert_eq!(
        can_push_subgame_pure(DEFAULT_SUBGAME_DEPTH_CAP, DEFAULT_SUBGAME_DEPTH_CAP),
        Err(SubgameStackBoundsError::DepthLimitReached {
            current: DEFAULT_SUBGAME_DEPTH_CAP,
            cap: DEFAULT_SUBGAME_DEPTH_CAP,
        })
    );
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

    assert_eq!(try_pop_subgame_pure(2, 0xABCD, 0xABCD, 100, 100), Ok(1));
    assert_eq!(
        try_pop_subgame_pure(0, 0xABCD, 0xABCD, 100, 100),
        Err(SubgameStackBoundsError::EmptySubgameStack)
    );
    assert_eq!(
        try_pop_subgame_pure(1, 0xABCD, 0x1234, 100, 100),
        Err(SubgameStackBoundsError::ParentChecksumMismatch {
            expected: 0xABCD,
            actual: 0x1234,
        })
    );
    assert_eq!(
        try_pop_subgame_pure(1, 0xABCD, 0xABCD, 100, 99),
        Err(SubgameStackBoundsError::CardCountMismatch {
            expected: 100,
            actual: 99,
        })
    );
}

#[test]
fn ownership_restoration_and_parent_life_loss_hold_strictly() {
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
    let reordered_after = [before[1], before[0]];
    assert_eq!(
        verify_ownership_restoration(&before, &reordered_after),
        Ok(2)
    );

    let stolen_after = [
        before[0],
        OwnedCardSlot {
            card_id: 2,
            owner_seat: 0,
        },
    ];
    assert!(matches!(
        verify_ownership_restoration(&before, &stolen_after),
        Err(SubgameStackBoundsError::OwnershipMismatch { card_id: 2, .. })
    ));

    let dup_after = [before[0], before[0]];
    assert!(matches!(
        verify_ownership_restoration(&before, &dup_after),
        Err(SubgameStackBoundsError::DuplicateCardId { card_id: 1 })
    ));

    assert!(verify_ownership_restoration_pair_pure(10, 2, 10, 2));
    assert!(!verify_ownership_restoration_pair_pure(10, 2, 10, 3));

    assert_eq!(
        resolve_parent_life_after_subgame_pure(20, SubgameLossPenalty::HalveLifeRoundedUp, false),
        20
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(19, SubgameLossPenalty::HalveLifeRoundedUp, true),
        9
    );
}
