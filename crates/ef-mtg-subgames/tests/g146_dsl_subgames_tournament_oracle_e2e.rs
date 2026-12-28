//! G146 E2E coverage for `ef-mtg-subgames`: depth caps, ownership restoration,
//! and CR 727.4 life-loss overflow safety.

#![forbid(unsafe_code)]

use ef_mtg_subgames::{
    HARD_SUBGAME_DEPTH_CAP, SubgameLossPenalty, can_push_subgame_pure, compute_life_loss,
    verify_ownership_restoration_pair_pure,
};

#[test]
fn subgame_depth_life_loss_and_ownership_bounds_hold() {
    assert!(can_push_subgame_pure(0, HARD_SUBGAME_DEPTH_CAP).is_ok());
    assert!(can_push_subgame_pure(HARD_SUBGAME_DEPTH_CAP, HARD_SUBGAME_DEPTH_CAP).is_err());
    assert_eq!(
        compute_life_loss(i32::MAX, SubgameLossPenalty::HalveLifeRoundedUp),
        1_073_741_824
    );
    assert_eq!(
        compute_life_loss(-10, SubgameLossPenalty::HalveLifeRoundedUp),
        0
    );
    assert!(verify_ownership_restoration_pair_pure(100, 1, 100, 1));
    assert!(!verify_ownership_restoration_pair_pure(100, 1, 100, 2));
}
