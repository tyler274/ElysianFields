//! G146 E2E coverage for `ef-ranked-season-ops`: monotonic season decay
//! clamping, floor protection, and bounded tier reward caps.

#![forbid(unsafe_code)]

use ef_ranked_season_ops::{apply_season_rating_decay_pure, tier_reward_cap_pure};

#[test]
fn ranked_season_decay_and_reward_caps_stay_bounded() {
    let decayed = apply_season_rating_decay_pure(1_800, 1_200, u16::MAX);
    assert!(decayed.rating_after <= decayed.rating_before);
    assert!(decayed.rating_after >= 1_200);

    let floored = apply_season_rating_decay_pure(1_000, 1_200, u16::MAX);
    assert_eq!(floored.decay_applied, 0);
    assert_eq!(floored.rating_after, 1_000);

    assert_eq!(tier_reward_cap_pure(255), 0);
    assert!(tier_reward_cap_pure(5) >= tier_reward_cap_pure(0));
}
