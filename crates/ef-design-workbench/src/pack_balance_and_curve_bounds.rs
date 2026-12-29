//! Pure-integer mana-curve histogram conservation
//! (`sum(buckets) == total_nonlands`), color-balance basis-point clamping
//! (`0..=10_000`), and deterministic duplicate card-ID rejection for
//! `ef-design-workbench`.

use std::collections::BTreeSet;

use crate::balance::{ColorPieStats, ManaCurveStats};
use crate::schema::DesignPack;

/// Maximum basis-point share (`100.00%`).
pub const BPS_MAX: u32 = 10_000;

/// Fixed bucket count for canonical mana-curve arrays (`MV 0..=5` + `6+`).
pub const MAX_CURVE_BUCKETS: usize = 7;

/// Number of unconditional Kani proof harnesses in this module.
pub const WORKBENCH_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded pack-balance and curve validators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchBoundsError {
    /// Sum of mana-curve buckets did not equal `total_nonlands`.
    CurveSumMismatch {
        /// Checked sum across curve buckets.
        bucket_sum: u32,
        /// Expected non-land card count.
        total_nonlands: u32,
    },
    /// Summing curve buckets overflowed `u32::MAX`.
    CounterOverflow,
    /// Card identifier was empty or whitespace-only.
    EmptyCardId,
    /// Duplicate card identifier detected inside a pack.
    DuplicateCardId,
    /// Color share denominator was zero.
    ZeroColorTotal,
}

/// Clamps a basis-point value into `[0, BPS_MAX]`.
#[must_use]
pub const fn clamp_balance_bps_pure(raw_bps: u32) -> u32 {
    if raw_bps > BPS_MAX { BPS_MAX } else { raw_bps }
}

/// Computes an integer floored basis-point color share clamped to `[0, BPS_MAX]`.
///
/// # Errors
///
/// Returns [`WorkbenchBoundsError::ZeroColorTotal`] when `total_count == 0`.
#[allow(clippy::cast_possible_truncation)]
pub const fn color_share_bps_pure(
    color_count: u32,
    total_count: u32,
) -> Result<u32, WorkbenchBoundsError> {
    if total_count == 0 {
        return Err(WorkbenchBoundsError::ZeroColorTotal);
    }
    let raw = ((color_count as u128) * (BPS_MAX as u128)) / (total_count as u128);
    if raw >= BPS_MAX as u128 {
        Ok(BPS_MAX)
    } else {
        Ok(raw as u32)
    }
}

/// Sums a fixed mana-curve bucket array using checked `u32` addition.
///
/// # Errors
///
/// Returns [`WorkbenchBoundsError::CounterOverflow`] if the sum exceeds
/// `u32::MAX`.
pub const fn sum_curve_buckets_pure(
    buckets: [u32; MAX_CURVE_BUCKETS],
) -> Result<u32, WorkbenchBoundsError> {
    let mut sum: u32 = 0;
    let mut idx: usize = 0;
    while idx < MAX_CURVE_BUCKETS {
        let Some(next) = sum.checked_add(buckets[idx]) else {
            return Err(WorkbenchBoundsError::CounterOverflow);
        };
        sum = next;
        idx += 1;
    }
    Ok(sum)
}

/// Validates exact mana-curve conservation: `sum(buckets) == total_nonlands`.
///
/// # Errors
///
/// Returns [`WorkbenchBoundsError::CounterOverflow`] on sum overflow or
/// [`WorkbenchBoundsError::CurveSumMismatch`] when `bucket_sum != total_nonlands`.
pub const fn validate_curve_conservation_pure(
    buckets: [u32; MAX_CURVE_BUCKETS],
    total_nonlands: u32,
) -> Result<u32, WorkbenchBoundsError> {
    let bucket_sum = match sum_curve_buckets_pure(buckets) {
        Ok(sum) => sum,
        Err(err) => return Err(err),
    };
    if bucket_sum == total_nonlands {
        Ok(bucket_sum)
    } else {
        Err(WorkbenchBoundsError::CurveSumMismatch {
            bucket_sum,
            total_nonlands,
        })
    }
}

/// Validates exact conservation on a crate [`ManaCurveStats`] report.
///
/// # Errors
///
/// Returns [`WorkbenchBoundsError::CounterOverflow`] on sum overflow or
/// [`WorkbenchBoundsError::CurveSumMismatch`] when the bucket sum differs from
/// `stats.total_nonland_cards`.
pub fn validate_mana_curve_stats(stats: &ManaCurveStats) -> Result<u32, WorkbenchBoundsError> {
    let mut sum: u32 = 0;
    for &count in stats.curve_counts.values() {
        sum = sum
            .checked_add(count)
            .ok_or(WorkbenchBoundsError::CounterOverflow)?;
    }
    if sum == stats.total_nonland_cards {
        Ok(sum)
    } else {
        Err(WorkbenchBoundsError::CurveSumMismatch {
            bucket_sum: sum,
            total_nonlands: stats.total_nonland_cards,
        })
    }
}

/// Returns deterministically ordered `(color, clamped_bps)` pairs from a
/// [`ColorPieStats`] summary, clamping every share into `0..=BPS_MAX`.
#[must_use]
pub fn clamp_color_pie_shares_bps(stats: &ColorPieStats) -> Vec<(String, u32)> {
    stats
        .shares_bps
        .iter()
        .map(|(color, &share)| (color.clone(), clamp_balance_bps_pure(share)))
        .collect()
}

/// Validates that every card in `pack` has a non-empty, unique `card_id`
/// using a deterministic `BTreeSet`.
///
/// # Errors
///
/// Returns [`WorkbenchBoundsError::EmptyCardId`] on blank identifiers or
/// [`WorkbenchBoundsError::DuplicateCardId`] when any identifier repeats.
pub fn validate_unique_pack_card_ids(pack: &DesignPack) -> Result<usize, WorkbenchBoundsError> {
    let mut seen = BTreeSet::new();
    for card in &pack.cards {
        let trimmed = card.card_id.as_str().trim();
        if trimmed.is_empty() {
            return Err(WorkbenchBoundsError::EmptyCardId);
        }
        if !seen.insert(trimmed) {
            return Err(WorkbenchBoundsError::DuplicateCardId);
        }
    }
    Ok(seen.len())
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_curve_histogram_conservation_exact() {
        let buckets = [
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
            kani::any::<u32>(),
        ];
        let total_nonlands: u32 = kani::any();

        let ref_sum = (buckets[0] as u128)
            + (buckets[1] as u128)
            + (buckets[2] as u128)
            + (buckets[3] as u128)
            + (buckets[4] as u128)
            + (buckets[5] as u128)
            + (buckets[6] as u128);

        match validate_curve_conservation_pure(buckets, total_nonlands) {
            Ok(sum) => {
                assert!(ref_sum <= u32::MAX as u128);
                assert_eq!(sum as u128, ref_sum);
                assert_eq!(sum, total_nonlands);
            }
            Err(WorkbenchBoundsError::CounterOverflow) => {
                assert!(ref_sum > u32::MAX as u128);
            }
            Err(WorkbenchBoundsError::CurveSumMismatch {
                bucket_sum,
                total_nonlands: expected,
            }) => {
                assert!(ref_sum <= u32::MAX as u128);
                assert_eq!(bucket_sum as u128, ref_sum);
                assert_eq!(expected, total_nonlands);
                assert!(bucket_sum != total_nonlands);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_color_balance_bps_clamped_and_safe() {
        let raw_bps: u32 = kani::any();
        let clamped = clamp_balance_bps_pure(raw_bps);
        assert!(clamped <= BPS_MAX);
        assert_eq!(clamp_balance_bps_pure(clamped), clamped);

        let color_count: u32 = kani::any();
        let total_count: u32 = kani::any();
        match color_share_bps_pure(color_count, total_count) {
            Ok(bps) => {
                assert!(total_count > 0);
                assert!(bps <= BPS_MAX);
                if color_count <= total_count {
                    let expected =
                        ((color_count as u128) * (BPS_MAX as u128)) / (total_count as u128);
                    assert_eq!(bps as u128, expected);
                } else {
                    assert_eq!(bps, BPS_MAX);
                }
            }
            Err(WorkbenchBoundsError::ZeroColorTotal) => {
                assert_eq!(total_count, 0);
            }
            Err(_) => unreachable!(),
        }
    }
}
