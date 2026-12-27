//! Pure-integer mana-value sum conservation, creature power/toughness clamping,
//! and deterministic card-ID uniqueness guards for the card factory.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum permitted total mana value for a compiled card.
pub const MAX_TOTAL_MANA_VALUE: u32 = 100;
/// Minimum allowed creature power or toughness value.
pub const MIN_CREATURE_STAT: i32 = -20;
/// Maximum allowed creature power or toughness value.
pub const MAX_CREATURE_STAT: i32 = 99;
/// Number of unconditional Kani proof harnesses in this module.
pub const CARD_FACTORY_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer pip counts across WUBRG, colorless, and generic mana buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ManaPipBreakdown {
    /// White mana pips (`{W}`).
    pub white: u32,
    /// Blue mana pips (`{U}`).
    pub blue: u32,
    /// Black mana pips (`{B}`).
    pub black: u32,
    /// Red mana pips (`{R}`).
    pub red: u32,
    /// Green mana pips (`{G}`).
    pub green: u32,
    /// Colorless mana pips (`{C}`).
    pub colorless: u32,
    /// Generic mana amount (`{N}`).
    pub generic: u32,
}

/// Clamped integer creature power and toughness pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatureStatsInt {
    /// Creature power.
    pub power: i32,
    /// Creature toughness.
    pub toughness: i32,
}

/// Errors emitted by fail-closed card factory stat, mana, and ID validators.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CardFactoryBoundsError {
    /// Summing mana pip buckets overflowed `u32`.
    #[error("mana value sum overflowed u32")]
    ManaValueOverflow,
    /// Computed mana value exceeded `MAX_TOTAL_MANA_VALUE`.
    #[error("mana value {mana_value} exceeds maximum {max_allowed}")]
    ManaValueExceedsCap {
        /// Computed mana value.
        mana_value: u32,
        /// Configured ceiling.
        max_allowed: u32,
    },
    /// Declared mana value did not match the sum of pip buckets.
    #[error("mana value mismatch: expected {expected}, computed {computed}")]
    ManaValueMismatch {
        /// Declared mana value.
        expected: u32,
        /// Summed pip mana value.
        computed: u32,
    },
    /// Creature power or toughness fell outside safe integer bounds.
    #[error(
        "creature stats {power}/{toughness} outside bounds [{MIN_CREATURE_STAT}, {MAX_CREATURE_STAT}]"
    )]
    StatOutOfBounds {
        /// Provided power.
        power: i32,
        /// Provided toughness.
        toughness: i32,
    },
    /// Card identifier was empty or whitespace-only.
    #[error("card ID must not be empty")]
    EmptyCardId,
    /// Duplicate card identifier detected within a batch.
    #[error("duplicate card ID '{card_id}'")]
    DuplicateCardId {
        /// Repeated card identifier.
        card_id: String,
    },
}

/// Computes the exact checked sum of all WUBRG, colorless, and generic mana pips.
#[must_use]
pub const fn sum_mana_value_checked_pure(pips: ManaPipBreakdown) -> Option<u32> {
    let mut sum = pips.white;
    sum = match sum.checked_add(pips.blue) {
        Some(v) => v,
        None => return None,
    };
    sum = match sum.checked_add(pips.black) {
        Some(v) => v,
        None => return None,
    };
    sum = match sum.checked_add(pips.red) {
        Some(v) => v,
        None => return None,
    };
    sum = match sum.checked_add(pips.green) {
        Some(v) => v,
        None => return None,
    };
    sum = match sum.checked_add(pips.colorless) {
        Some(v) => v,
        None => return None,
    };
    sum.checked_add(pips.generic)
}

/// Checks exact mana-value conservation and enforces `expected_mv <= MAX_TOTAL_MANA_VALUE`.
#[must_use]
pub const fn validate_mana_value_conservation_pure(
    pips: ManaPipBreakdown,
    expected_mv: u32,
) -> bool {
    if expected_mv > MAX_TOTAL_MANA_VALUE {
        return false;
    }
    match sum_mana_value_checked_pure(pips) {
        Some(sum) => sum == expected_mv,
        None => false,
    }
}

/// Validates mana pip conservation fail-closed with descriptive errors.
///
/// # Errors
/// Returns [`CardFactoryBoundsError`] on overflow, cap violation, or sum mismatch.
pub const fn validate_mana_pip_breakdown(
    pips: ManaPipBreakdown,
    expected_mv: u32,
) -> Result<u32, CardFactoryBoundsError> {
    let Some(computed) = sum_mana_value_checked_pure(pips) else {
        return Err(CardFactoryBoundsError::ManaValueOverflow);
    };
    if computed > MAX_TOTAL_MANA_VALUE {
        return Err(CardFactoryBoundsError::ManaValueExceedsCap {
            mana_value: computed,
            max_allowed: MAX_TOTAL_MANA_VALUE,
        });
    }
    if computed != expected_mv {
        return Err(CardFactoryBoundsError::ManaValueMismatch {
            expected: expected_mv,
            computed,
        });
    }
    Ok(computed)
}

/// Clamps a single creature stat into `MIN_CREATURE_STAT..=MAX_CREATURE_STAT`.
#[must_use]
pub const fn clamp_creature_stat_pure(raw: i32) -> i32 {
    if raw < MIN_CREATURE_STAT {
        MIN_CREATURE_STAT
    } else if raw > MAX_CREATURE_STAT {
        MAX_CREATURE_STAT
    } else {
        raw
    }
}

/// Clamps creature power and toughness simultaneously into safe bounds.
#[must_use]
pub const fn clamp_creature_stats_pure(power: i32, toughness: i32) -> CreatureStatsInt {
    CreatureStatsInt {
        power: clamp_creature_stat_pure(power),
        toughness: clamp_creature_stat_pure(toughness),
    }
}

/// Returns `true` when both stats lie within `MIN_CREATURE_STAT..=MAX_CREATURE_STAT`.
#[must_use]
pub const fn validate_creature_stats_pure(power: i32, toughness: i32) -> bool {
    power >= MIN_CREATURE_STAT
        && power <= MAX_CREATURE_STAT
        && toughness >= MIN_CREATURE_STAT
        && toughness <= MAX_CREATURE_STAT
}

/// Validates creature power and toughness fail-closed.
///
/// # Errors
/// Returns [`CardFactoryBoundsError::StatOutOfBounds`] if either stat is out of bounds.
pub const fn validate_creature_stats(
    power: i32,
    toughness: i32,
) -> Result<CreatureStatsInt, CardFactoryBoundsError> {
    if !validate_creature_stats_pure(power, toughness) {
        return Err(CardFactoryBoundsError::StatOutOfBounds { power, toughness });
    }
    Ok(CreatureStatsInt { power, toughness })
}

/// Validates that all card IDs in `ids` are non-empty and deterministically unique.
///
/// Returns the verified unique count.
///
/// # Errors
/// Fails closed on empty/whitespace-only IDs or duplicates.
pub fn validate_unique_card_ids(ids: &[&str]) -> Result<usize, CardFactoryBoundsError> {
    let mut seen = BTreeSet::new();
    for &id in ids {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err(CardFactoryBoundsError::EmptyCardId);
        }
        if !seen.insert(trimmed) {
            return Err(CardFactoryBoundsError::DuplicateCardId {
                card_id: trimmed.to_owned(),
            });
        }
    }
    Ok(seen.len())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_mana_value_sum_conservation_and_cap() {
        let pips = ManaPipBreakdown {
            white: kani::any(),
            blue: kani::any(),
            black: kani::any(),
            red: kani::any(),
            green: kani::any(),
            colorless: kani::any(),
            generic: kani::any(),
        };
        let expected_mv: u32 = kani::any();
        let math_sum = (pips.white as u128)
            + (pips.blue as u128)
            + (pips.black as u128)
            + (pips.red as u128)
            + (pips.green as u128)
            + (pips.colorless as u128)
            + (pips.generic as u128);

        match sum_mana_value_checked_pure(pips) {
            Some(v) => {
                assert!(math_sum <= (u32::MAX as u128));
                assert!((v as u128) == math_sum);
            }
            None => {
                assert!(math_sum > (u32::MAX as u128));
            }
        }

        let valid = validate_mana_value_conservation_pure(pips, expected_mv);
        assert!(
            valid == (math_sum == (expected_mv as u128) && expected_mv <= MAX_TOTAL_MANA_VALUE)
        );
    }

    #[kani::proof]
    fn kani_creature_stats_clamp_and_idempotence() {
        let power: i32 = kani::any();
        let toughness: i32 = kani::any();

        let clamped = clamp_creature_stats_pure(power, toughness);
        assert!(validate_creature_stats_pure(
            clamped.power,
            clamped.toughness
        ));
        let reclamped = clamp_creature_stats_pure(clamped.power, clamped.toughness);
        assert!(reclamped == clamped);
    }
}
