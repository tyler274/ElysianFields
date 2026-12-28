//! Integration tests verifying CR 727 subgame nesting-depth clamping,
//! push/pop stack symmetry, and card-count partition conservation.

use ef_recursive_subgame_engine::{
    CardPartition, MAX_SUBGAME_DEPTH, MIN_SUBGAME_DEPTH, SUBGAME_BOUNDS_KANI_HARNESS_COUNT,
    SubgameBoundsError, SubgameDepthState, clamp_subgame_depth_cap_pure, clamp_subgame_depth_pure,
    partition_cards_pure, pop_subgame_depth_pure, push_subgame_depth_pure,
    restore_parent_cards_pure, validate_card_partition_conservation_pure,
};

#[test]
fn subgame_depth_clamping_and_push_pop_symmetry_hold() {
    assert_eq!(SUBGAME_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_SUBGAME_DEPTH, 0);
    assert_eq!(clamp_subgame_depth_cap_pure(0), 0);
    assert_eq!(clamp_subgame_depth_cap_pure(2), 2);
    assert_eq!(clamp_subgame_depth_cap_pure(usize::MAX), MAX_SUBGAME_DEPTH);
    assert_eq!(clamp_subgame_depth_pure(99, 2), 2);
    assert_eq!(clamp_subgame_depth_pure(99, 99), MAX_SUBGAME_DEPTH);

    assert_eq!(
        pop_subgame_depth_pure(0),
        Err(SubgameBoundsError::EmptySubgameStack)
    );
    assert_eq!(
        push_subgame_depth_pure(MAX_SUBGAME_DEPTH, MAX_SUBGAME_DEPTH),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    );

    let mut state = SubgameDepthState::new(MAX_SUBGAME_DEPTH);
    assert!(state.is_at_root());
    for expected in 1..=MAX_SUBGAME_DEPTH {
        state = state.push_subgame_pure().expect("within depth cap");
        assert_eq!(state.current_depth, expected);
    }
    assert_eq!(
        state.push_subgame_pure(),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    );
    for expected in (0..MAX_SUBGAME_DEPTH).rev() {
        state = state.pop_subgame_pure().expect("unwind to parent");
        assert_eq!(state.current_depth, expected);
    }
    assert!(state.is_at_root());
    assert_eq!(
        state.pop_subgame_pure(),
        Err(SubgameBoundsError::EmptySubgameStack)
    );
}

#[test]
fn card_partition_and_restoration_conserve_exact_totals() {
    assert_eq!(
        partition_cards_pure(100, 101),
        Err(SubgameBoundsError::SubgameCardCountExceedsTotal {
            subgame_cards: 101,
            total_cards: 100,
        })
    );

    let part = partition_cards_pure(100, 63).expect("valid partition");
    assert!(part.is_conserved());
    assert_eq!(part.subgame_cards, 63);
    assert_eq!(part.remaining_cards, 37);
    assert_eq!(restore_parent_cards_pure(part), Ok(100));

    let bad = CardPartition {
        total_cards: 100,
        subgame_cards: 63,
        remaining_cards: 36,
    };
    assert!(!bad.is_conserved());
    assert_eq!(
        restore_parent_cards_pure(bad),
        Err(SubgameBoundsError::PartitionConservationMismatch {
            subgame_cards: 63,
            remaining_cards: 36,
            total_cards: 100,
        })
    );

    assert_eq!(
        validate_card_partition_conservation_pure(u32::MAX, 1, 0),
        Err(SubgameBoundsError::PartitionConservationMismatch {
            subgame_cards: u32::MAX,
            remaining_cards: 1,
            total_cards: 0,
        })
    );
}
