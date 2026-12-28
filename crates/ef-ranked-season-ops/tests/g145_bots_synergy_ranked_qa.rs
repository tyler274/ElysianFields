//! G145 E2E QA suite for `ef-ranked-season-ops` verifying idempotent season
//! reward claims, bounded monotonic rating decay, and overflow-safe payout caps.

#![forbid(unsafe_code)]

use ef_ranked_season_ops::{
    MAX_INACTIVE_DAYS_CAP, MAX_SEASON_REWARD_COINS, MAX_TIER_ORDINAL, RewardClaimError,
    SeasonRewardClaimLedger, apply_season_rating_decay_pure, tier_reward_cap_pure,
};

#[test]
fn season_reward_ledger_is_idempotent_bounded_and_blocks_unearned_tiers() {
    let mut ledger = SeasonRewardClaimLedger::new(3);
    assert_eq!(
        ledger.claim_tier(4),
        Err(RewardClaimError::TierNotReached {
            requested: 4,
            highest_achieved: 3,
        })
    );
    assert_eq!(
        ledger.claim_tier(MAX_TIER_ORDINAL + 1),
        Err(RewardClaimError::InvalidTierOrdinal {
            tier: MAX_TIER_ORDINAL + 1,
        })
    );

    let first = ledger.claim_tier(2).expect("first claim succeeds");
    assert_eq!(first, tier_reward_cap_pure(2));
    assert_eq!(
        ledger.claim_tier(2),
        Err(RewardClaimError::AlreadyClaimed { tier: 2 })
    );

    let mut full = SeasonRewardClaimLedger::new(MAX_TIER_ORDINAL);
    for t in 0..=MAX_TIER_ORDINAL {
        let _ = full.claim_tier(t).expect("claim all reached tiers");
    }
    assert!(full.total_coins_granted <= MAX_SEASON_REWARD_COINS);
}

#[test]
fn rating_decay_is_monotonic_capped_and_respects_floor() {
    let d0 = apply_season_rating_decay_pure(2_000, 1_200, 0);
    let d7 = apply_season_rating_decay_pure(2_000, 1_200, 7);
    let d30 = apply_season_rating_decay_pure(2_000, 1_200, 30);
    let dmax = apply_season_rating_decay_pure(2_000, 1_200, u16::MAX);

    assert_eq!(d0.decay_applied, 0);
    assert_eq!(d7.decay_applied, 0);
    assert!(d30.rating_after < d7.rating_after);
    assert!(dmax.rating_after <= d30.rating_after);
    assert!(dmax.rating_after >= 1_200);
    assert_eq!(dmax.effective_inactive_days, MAX_INACTIVE_DAYS_CAP);
    assert_eq!(dmax.rating_after + dmax.decay_applied, dmax.rating_before);
}
