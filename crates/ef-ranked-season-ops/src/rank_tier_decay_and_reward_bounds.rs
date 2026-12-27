//! Pure-integer monotonic season-reset rating decay and idempotent bounded
//! tier-reward claim ledger for ranked season operations.
//!
//! Pure-Rust, zero-Bevy, pure integer, `wasm32`-clean, zero floats, zero
//! unordered maps/time/PRNG, pure ASCII, zero new local hash helpers.
//! Reuses `crate::rating::BPS_SCALE`.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::rating::BPS_SCALE;

/// Minimum allowable rating floor.
pub const MIN_RATING_FLOOR: u32 = 100;
/// Maximum allowable rating ceiling.
pub const MAX_RATING_CEIL: u32 = 4_000;
/// Grace period in inactive days before decay begins.
pub const GRACE_INACTIVE_DAYS: u16 = 7;
/// Maximum inactive days charged during a single decay evaluation.
pub const MAX_INACTIVE_DAYS_CAP: u16 = 90;
/// Rating points decayed per inactive day beyond the grace period.
pub const DECAY_POINTS_PER_DAY: u32 = 10;
/// Highest rank tier ordinal (`0..=5`, six tiers total).
pub const MAX_TIER_ORDINAL: u8 = 5;
/// Maximum cumulative coins awarded across all six ranked tiers in one season.
pub const MAX_SEASON_REWARD_COINS: u64 = 50_000;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const RANKED_DECAY_REWARD_KANI_HARNESS_COUNT: usize = 2;

const fn clamp_rating_u32(value: u32) -> u32 {
    if value < MIN_RATING_FLOOR {
        MIN_RATING_FLOOR
    } else if value > MAX_RATING_CEIL {
        MAX_RATING_CEIL
    } else {
        value
    }
}

/// Deterministic outcome of evaluating monotonic rating decay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingDecayOutcome {
    pub rating_before: u32,
    pub rating_after: u32,
    pub floor_used: u32,
    pub effective_inactive_days: u16,
    pub decay_applied: u32,
    pub bps_scale: u16,
}

/// Applies monotonic inactivity/season-reset rating decay.
///
/// Guarantees:
/// - `rating_after <= rating_before` (never increases rating).
/// - `rating_after >= floor_used` whenever `rating_before >= floor_used`.
/// - `effective_inactive_days <= MAX_INACTIVE_DAYS_CAP`.
/// - Monotonic non-increasing in `inactive_days`.
#[must_use]
pub const fn apply_season_rating_decay_pure(
    rating: u32,
    floor: u32,
    inactive_days: u16,
) -> RatingDecayOutcome {
    let rating_before = clamp_rating_u32(rating);
    let floor_used = clamp_rating_u32(floor);
    let effective_inactive_days = if inactive_days > MAX_INACTIVE_DAYS_CAP {
        MAX_INACTIVE_DAYS_CAP
    } else {
        inactive_days
    };

    if effective_inactive_days <= GRACE_INACTIVE_DAYS || rating_before <= floor_used {
        return RatingDecayOutcome {
            rating_before,
            rating_after: rating_before,
            floor_used,
            effective_inactive_days,
            decay_applied: 0,
            bps_scale: BPS_SCALE as u16,
        };
    }

    let chargeable_days = (effective_inactive_days - GRACE_INACTIVE_DAYS) as u32;
    let raw_decay = chargeable_days.saturating_mul(DECAY_POINTS_PER_DAY);
    let headroom = rating_before - floor_used;
    let decay_applied = if raw_decay > headroom {
        headroom
    } else {
        raw_decay
    };
    RatingDecayOutcome {
        rating_before,
        rating_after: rating_before - decay_applied,
        floor_used,
        effective_inactive_days,
        decay_applied,
        bps_scale: BPS_SCALE as u16,
    }
}

/// Returns the bounded coin payout cap for a rank tier ordinal (`0..=5`).
#[must_use]
pub const fn tier_reward_cap_pure(tier_ord: u8) -> u64 {
    match tier_ord {
        0 => 500,
        1 => 1_000,
        2 => 2_500,
        3 => 5_000,
        4 => 12_000,
        5 => 25_000,
        _ => 0,
    }
}

/// Pure single-claim reward bitmask transition.
///
/// Returns `(next_claimed_mask, coins_awarded, granted)`. On rejection,
/// returns `(claimed_mask, 0, false)` with zero state mutation.
#[must_use]
pub const fn try_claim_tier_reward_mask_pure(
    claimed_mask: u8,
    highest_achieved_tier: u8,
    requested_tier: u8,
) -> (u8, u64, bool) {
    if requested_tier > MAX_TIER_ORDINAL || requested_tier > highest_achieved_tier {
        return (claimed_mask, 0, false);
    }
    let bit = 1u8 << requested_tier;
    if (claimed_mask & bit) != 0 {
        return (claimed_mask, 0, false);
    }
    (
        claimed_mask | bit,
        tier_reward_cap_pure(requested_tier),
        true,
    )
}

/// Errors emitted by [`SeasonRewardClaimLedger`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RewardClaimError {
    #[error("rank tier ordinal {tier} out of range 0..={MAX_TIER_ORDINAL}")]
    InvalidTierOrdinal { tier: u8 },
    #[error("tier {requested} not reached (highest achieved={highest_achieved})")]
    TierNotReached { requested: u8, highest_achieved: u8 },
    #[error("reward for tier {tier} has already been claimed")]
    AlreadyClaimed { tier: u8 },
    #[error("season reward cap exceeded ({next} > {MAX_SEASON_REWARD_COINS})")]
    RewardCapExceeded { next: u64 },
}

/// Stateful idempotent season reward claim ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonRewardClaimLedger {
    pub highest_achieved_tier: u8,
    pub claimed_mask: u8,
    pub total_coins_granted: u64,
}

impl SeasonRewardClaimLedger {
    /// Creates a new reward claim ledger for a player's highest achieved tier.
    #[must_use]
    pub const fn new(highest_achieved_tier: u8) -> Self {
        let clamped = if highest_achieved_tier > MAX_TIER_ORDINAL {
            MAX_TIER_ORDINAL
        } else {
            highest_achieved_tier
        };
        Self {
            highest_achieved_tier: clamped,
            claimed_mask: 0,
            total_coins_granted: 0,
        }
    }

    /// Attempts to claim `tier_ord` exactly once, rejecting duplicates and overflows.
    pub fn claim_tier(&mut self, tier_ord: u8) -> Result<u64, RewardClaimError> {
        if tier_ord > MAX_TIER_ORDINAL {
            return Err(RewardClaimError::InvalidTierOrdinal { tier: tier_ord });
        }
        if tier_ord > self.highest_achieved_tier {
            return Err(RewardClaimError::TierNotReached {
                requested: tier_ord,
                highest_achieved: self.highest_achieved_tier,
            });
        }
        let bit = 1u8 << tier_ord;
        if (self.claimed_mask & bit) != 0 {
            return Err(RewardClaimError::AlreadyClaimed { tier: tier_ord });
        }
        let (next_mask, payout, ok) = try_claim_tier_reward_mask_pure(
            self.claimed_mask,
            self.highest_achieved_tier,
            tier_ord,
        );
        if !ok {
            return Err(RewardClaimError::AlreadyClaimed { tier: tier_ord });
        }
        let next_total = self
            .total_coins_granted
            .checked_add(payout)
            .ok_or(RewardClaimError::RewardCapExceeded { next: u64::MAX })?;
        if next_total > MAX_SEASON_REWARD_COINS {
            return Err(RewardClaimError::RewardCapExceeded { next: next_total });
        }
        self.claimed_mask = next_mask;
        self.total_coins_granted = next_total;
        Ok(payout)
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves rating decay is monotonic, capped by `MAX_INACTIVE_DAYS_CAP`,
    /// never increases rating, and never drops below floor with zero assumption escapes.
    #[kani::proof]
    fn verify_rating_decay_monotonic_and_floor_safe() {
        let rating: u32 = kani::any();
        let floor: u32 = kani::any();
        let days_a: u16 = kani::any();
        let days_b: u16 = kani::any();

        let out_a = apply_season_rating_decay_pure(rating, floor, days_a);
        assert!(out_a.effective_inactive_days <= MAX_INACTIVE_DAYS_CAP);
        assert!(out_a.rating_after <= out_a.rating_before);
        assert!(out_a.rating_after + out_a.decay_applied == out_a.rating_before);
        if out_a.rating_before >= out_a.floor_used {
            assert!(out_a.rating_after >= out_a.floor_used);
        }

        if days_a <= days_b {
            let out_b = apply_season_rating_decay_pure(rating, floor, days_b);
            assert!(out_b.rating_after <= out_a.rating_after);
        }
    }

    /// Proves reward claim ledger enforces single-claim idempotency and
    /// bounded tier payouts across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_reward_claim_single_claim_and_cap_safe() {
        let claimed_mask: u8 = kani::any();
        let highest_tier: u8 = kani::any();
        let requested_tier: u8 = kani::any();

        let (next_mask, payout, ok) =
            try_claim_tier_reward_mask_pure(claimed_mask, highest_tier, requested_tier);
        if ok {
            assert!(requested_tier <= MAX_TIER_ORDINAL);
            assert!(requested_tier <= highest_tier);
            assert!(payout == tier_reward_cap_pure(requested_tier));
            assert!(payout <= MAX_SEASON_REWARD_COINS);
            assert!((claimed_mask & (1u8 << requested_tier)) == 0);
            assert!((next_mask & (1u8 << requested_tier)) != 0);

            let (re_mask, re_payout, re_ok) =
                try_claim_tier_reward_mask_pure(next_mask, highest_tier, requested_tier);
            assert!(!re_ok);
            assert!(re_mask == next_mask);
            assert!(re_payout == 0);
        } else {
            assert!(next_mask == claimed_mask);
            assert!(payout == 0);
        }
    }
}
