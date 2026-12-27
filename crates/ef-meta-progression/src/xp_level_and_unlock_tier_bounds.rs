#![forbid(unsafe_code)]
//! Monotonic XP accumulation, level-curve clamping (`1..=max_level`), overflow-safe
//! XP award math, and idempotent unlock-tier claim bitmask invariants.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::ascension::MAX_ASCENSION;

/// Minimum player progression level.
pub const MIN_PROGRESSION_LEVEL: u16 = 1;

/// Default maximum player progression level.
pub const DEFAULT_MAX_PROGRESSION_LEVEL: u16 = 100;

/// Hard upper bound for configurable maximum progression level.
pub const HARD_MAX_PROGRESSION_LEVEL: u16 = 200;

/// Base XP step for the monotonic level curve.
pub const BASE_XP_PER_LEVEL: u64 = 1_000;

/// Maximum XP accepted from a single bounded award operation.
pub const MAX_SINGLE_XP_AWARD: u64 = 1_000_000;

/// Number of addressable reward tiers in the `u32` claim bitmask.
pub const UNLOCK_TIER_COUNT: u8 = 32;

/// Re-exported Ascension cap from [`crate::ascension::MAX_ASCENSION`].
pub const MAX_ASCENSION_BOUND: u8 = MAX_ASCENSION;

/// Deterministic snapshot of XP total and derived level bounded inside `1..=max_level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionXpState {
    pub total_xp: u64,
    pub level: u16,
    pub max_level: u16,
}

/// Outcome of an idempotent unlock-tier claim attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlockTierClaimResult {
    pub next_mask: u32,
    pub newly_claimed: bool,
}

/// Deterministic error returned when XP or unlock-tier bounds are violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XpBoundError {
    /// Unlock tier bit index fell outside `0..UNLOCK_TIER_COUNT`.
    TierIndexOutOfRange { tier_index: u8 },
    /// Player level has not reached the required threshold for this tier.
    TierLevelRequirementNotMet {
        current_level: u16,
        required_level: u16,
    },
    /// Awarding XP would overflow `u64` or exceed `max_total_xp`.
    XpBudgetOverflow,
}

/// Clamps a requested maximum progression level into
/// `[MIN_PROGRESSION_LEVEL, HARD_MAX_PROGRESSION_LEVEL]`.
#[must_use]
pub const fn clamp_max_progression_level_pure(requested_max: u16) -> u16 {
    if requested_max < MIN_PROGRESSION_LEVEL {
        MIN_PROGRESSION_LEVEL
    } else if requested_max > HARD_MAX_PROGRESSION_LEVEL {
        HARD_MAX_PROGRESSION_LEVEL
    } else {
        requested_max
    }
}

/// Cumulative XP required to reach `level` within `[1, clamp(max_level)]`.
///
/// Uses a closed-form quadratic integer curve:
/// `req(L) = BASE_XP_PER_LEVEL * (L - 1) * L / 2`, so `req(1) = 0` and
/// `req(L + 1) > req(L)` strictly for every `1 <= L < HARD_MAX_PROGRESSION_LEVEL`.
#[must_use]
pub const fn cumulative_xp_for_level_pure(level: u16, max_level: u16) -> u64 {
    let eff_max = clamp_max_progression_level_pure(max_level);
    let clamped_level = if level < MIN_PROGRESSION_LEVEL {
        MIN_PROGRESSION_LEVEL
    } else if level > eff_max {
        eff_max
    } else {
        level
    };
    let n = (clamped_level - 1) as u64;
    let triangular = n.saturating_mul(n + 1) / 2;
    BASE_XP_PER_LEVEL.saturating_mul(triangular)
}

/// Computes the highest level in `1..=clamp(max_level)` unlocked by `total_xp`.
#[must_use]
pub const fn level_for_xp_pure(total_xp: u64, max_level: u16) -> u16 {
    let eff_max = clamp_max_progression_level_pure(max_level);
    let mut lo: u16 = MIN_PROGRESSION_LEVEL;
    let mut hi: u16 = eff_max;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if cumulative_xp_for_level_pure(mid, eff_max) <= total_xp {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// Overflow-safe checked XP addition bounded by `max_total_xp`.
#[must_use]
pub const fn checked_add_xp_pure(current_xp: u64, award: u64, max_total_xp: u64) -> Option<u64> {
    match current_xp.checked_add(award) {
        Some(total) if total <= max_total_xp => Some(total),
        _ => None,
    }
}

/// Applies a clamped XP award (`0..=MAX_SINGLE_XP_AWARD`) monotonically and derives
/// the bounded progression level in `1..=clamp(max_level)`.
#[must_use]
pub const fn award_xp_bounded_pure(
    current_xp: u64,
    award: u64,
    max_level: u16,
) -> ProgressionXpState {
    let eff_max = clamp_max_progression_level_pure(max_level);
    let clamped_award = if award > MAX_SINGLE_XP_AWARD {
        MAX_SINGLE_XP_AWARD
    } else {
        award
    };
    let next_xp = current_xp.saturating_add(clamped_award);
    let level = level_for_xp_pure(next_xp, eff_max);
    ProgressionXpState {
        total_xp: next_xp,
        level,
        max_level: eff_max,
    }
}

/// Claims an unlock-tier bit idempotently once `current_level >= required_level`.
pub const fn claim_unlock_tier_idempotent_pure(
    claimed_mask: u32,
    tier_index: u8,
    current_level: u16,
    required_level: u16,
) -> Result<UnlockTierClaimResult, XpBoundError> {
    if tier_index >= UNLOCK_TIER_COUNT {
        return Err(XpBoundError::TierIndexOutOfRange { tier_index });
    }
    if current_level < required_level {
        return Err(XpBoundError::TierLevelRequirementNotMet {
            current_level,
            required_level,
        });
    }
    let bit = 1_u32 << tier_index;
    let already_claimed = (claimed_mask & bit) != 0;
    Ok(UnlockTierClaimResult {
        next_mask: claimed_mask | bit,
        newly_claimed: !already_claimed,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_xp_accumulation_and_level_bounds_monotonic() {
        let current_xp: u64 = kani::any();
        let award: u64 = kani::any();
        let max_level: u16 = kani::any();

        let eff_max = clamp_max_progression_level_pure(max_level);
        assert!(eff_max >= MIN_PROGRESSION_LEVEL);
        assert!(eff_max <= HARD_MAX_PROGRESSION_LEVEL);

        let before_level = level_for_xp_pure(current_xp, max_level);
        let after = award_xp_bounded_pure(current_xp, award, max_level);

        assert!(after.max_level == eff_max);
        assert!(after.total_xp >= current_xp);
        assert!(after.level >= MIN_PROGRESSION_LEVEL);
        assert!(after.level <= eff_max);
        assert!(after.level >= before_level);
    }

    #[kani::proof]
    fn kani_unlock_tier_claim_idempotent_and_safe() {
        let claimed_mask: u32 = kani::any();
        let tier_index: u8 = kani::any();
        let current_level: u16 = kani::any();
        let required_level: u16 = kani::any();

        match claim_unlock_tier_idempotent_pure(
            claimed_mask,
            tier_index,
            current_level,
            required_level,
        ) {
            Ok(first) => {
                assert!(tier_index < UNLOCK_TIER_COUNT);
                assert!(current_level >= required_level);
                let bit = 1_u32 << tier_index;
                assert!((first.next_mask & bit) != 0);
                assert!((first.next_mask & claimed_mask) == claimed_mask);
                if let Ok(second) = claim_unlock_tier_idempotent_pure(
                    first.next_mask,
                    tier_index,
                    current_level,
                    required_level,
                ) {
                    assert!(second.next_mask == first.next_mask);
                    assert!(!second.newly_claimed);
                } else {
                    assert!(false);
                }
            }
            Err(XpBoundError::TierIndexOutOfRange { tier_index: bad }) => {
                assert!(bad == tier_index && tier_index >= UNLOCK_TIER_COUNT);
            }
            Err(XpBoundError::TierLevelRequirementNotMet {
                current_level: cur,
                required_level: req,
            }) => {
                assert!(cur == current_level && req == required_level && cur < req);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }
}
