//! Integration tests for
//! `ef_ranked_season_ops::rank_tier_decay_and_reward_bounds`.

use ef_ranked_season_ops::{
    DECAY_POINTS_PER_DAY, GRACE_INACTIVE_DAYS, MAX_INACTIVE_DAYS_CAP, MAX_SEASON_REWARD_COINS,
    MAX_TIER_ORDINAL, RANKED_DECAY_REWARD_KANI_HARNESS_COUNT, RewardClaimError,
    SeasonRewardClaimLedger, apply_season_rating_decay_pure, tier_reward_cap_pure,
};

#[test]
fn rating_decay_is_monotonic_capped_and_floor_safe() {
    assert_eq!(RANKED_DECAY_REWARD_KANI_HARNESS_COUNT, 2);

    // Within grace period: zero decay.
    let grace = apply_season_rating_decay_pure(1_800, 1_200, GRACE_INACTIVE_DAYS);
    assert_eq!(grace.rating_after, 1_800);
    assert_eq!(grace.decay_applied, 0);

    // 17 inactive days -> 10 chargeable days -> 100 pts decay.
    let mid = apply_season_rating_decay_pure(1_800, 1_200, 17);
    assert_eq!(mid.rating_after, 1_700);
    assert_eq!(mid.decay_applied, 10 * DECAY_POINTS_PER_DAY);

    // Huge inactivity clamps to MAX_INACTIVE_DAYS_CAP and stops cleanly at floor.
    let floored = apply_season_rating_decay_pure(1_800, 1_200, 500);
    assert_eq!(floored.effective_inactive_days, MAX_INACTIVE_DAYS_CAP);
    assert_eq!(floored.rating_after, 1_200);
    assert_eq!(floored.decay_applied, 600);
    assert!(floored.rating_after <= mid.rating_after);

    // Already below floor: never increases or decreases further.
    let below = apply_season_rating_decay_pure(1_100, 1_200, 60);
    assert_eq!(below.rating_after, 1_100);
    assert_eq!(below.decay_applied, 0);
}

#[test]
fn reward_claim_ledger_is_idempotent_and_bounded() {
    let mut ledger = SeasonRewardClaimLedger::new(MAX_TIER_ORDINAL);
    let mut sum = 0u64;
    for tier in 0..=MAX_TIER_ORDINAL {
        let payout = ledger.claim_tier(tier).expect("first claim succeeds");
        assert_eq!(payout, tier_reward_cap_pure(tier));
        assert_eq!(
            ledger.claim_tier(tier),
            Err(RewardClaimError::AlreadyClaimed { tier })
        );
        sum += payout;
    }
    assert_eq!(ledger.total_coins_granted, sum);
    assert!(ledger.total_coins_granted <= MAX_SEASON_REWARD_COINS);

    assert_eq!(
        ledger.claim_tier(MAX_TIER_ORDINAL + 1),
        Err(RewardClaimError::InvalidTierOrdinal {
            tier: MAX_TIER_ORDINAL + 1
        })
    );

    let mut bronze = SeasonRewardClaimLedger::new(0);
    assert_eq!(
        bronze.claim_tier(3),
        Err(RewardClaimError::TierNotReached {
            requested: 3,
            highest_achieved: 0
        })
    );
    assert_eq!(bronze.claim_tier(0).unwrap(), 500);
}
