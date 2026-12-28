//! G146 E2E coverage for `ef-recursive-subgame-engine`: depth pop/push bounds
//! and overflow-safe card partition conservation.

#![forbid(unsafe_code)]

use ef_recursive_subgame_engine::{
    partition_cards_pure, pop_subgame_depth_pure, validate_card_partition_conservation_pure,
};

#[test]
fn recursive_subgame_partition_and_depth_bounds_hold() {
    assert!(pop_subgame_depth_pure(0).is_err());
    assert_eq!(pop_subgame_depth_pure(2), Ok(1));

    let part = partition_cards_pure(100, 40).expect("valid partition");
    assert_eq!(part.remaining_cards, 60);
    assert_eq!(
        validate_card_partition_conservation_pure(40, 60, 100),
        Ok(100)
    );
    assert!(validate_card_partition_conservation_pure(u32::MAX, 1, u32::MAX).is_err());
    assert!(partition_cards_pure(10, 11).is_err());
}
