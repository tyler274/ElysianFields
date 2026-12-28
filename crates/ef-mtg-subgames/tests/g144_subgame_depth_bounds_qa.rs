#![forbid(unsafe_code)]

use ef_mtg_subgames::{
    HARD_SUBGAME_DEPTH_CAP, SubgameLossPenalty, SubgameStackBoundsError, can_push_subgame_pure,
    resolve_parent_life_after_subgame_pure,
};

#[test]
fn g144_subgame_depth_caps_and_life_penalty_bounds() {
    assert_eq!(
        can_push_subgame_pure(0, 0),
        Err(SubgameStackBoundsError::InvalidDepthCap { cap: 0 })
    );
    assert_eq!(
        can_push_subgame_pure(0, HARD_SUBGAME_DEPTH_CAP + 1),
        Err(SubgameStackBoundsError::InvalidDepthCap {
            cap: HARD_SUBGAME_DEPTH_CAP + 1
        })
    );
    assert_eq!(can_push_subgame_pure(0, 4), Ok(1));
    assert_eq!(
        can_push_subgame_pure(4, 4),
        Err(SubgameStackBoundsError::DepthLimitReached { current: 4, cap: 4 })
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(19, SubgameLossPenalty::HalveLifeRoundedUp, true),
        9
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(19, SubgameLossPenalty::HalveLifeRoundedUp, false),
        19
    );
}
