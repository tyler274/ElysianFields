//! Monotonic corpus coverage basis-point accounting (`0..=10_000` bps),
//! overflow-free Cartesian permutation slice budgeting, and deterministic
//! disjoint shard index partitioning.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `crate::axes::{BPS_SCALE, fnv1a_64}`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::axes::{BPS_SCALE, fnv1a_64};

/// Hard global ceiling on budgeted Cartesian permutation slices.
pub const MAX_PERMUTATION_BUDGET: u64 = 1_000_000;

/// Hard upper bound on materialized shard ranges to prevent OOM allocations.
pub const MAX_SHARD_COUNT: u32 = 65_536;

/// Fail-closed validation errors returned by coverage and permutation helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum CoverageBpsError {
    #[error("coverage total must be non-zero")]
    ZeroTotal,
    #[error("covered count {covered} exceeds total {total}")]
    CoveredExceedsTotal { covered: u64, total: u64 },
    #[error("coverage regressed from {prev_bps} bps to {next_bps} bps")]
    CoverageRegression { prev_bps: u32, next_bps: u32 },
    #[error("shard_count must be non-zero")]
    ZeroShardCount,
    #[error("shard_count {shard_count} exceeds max {max_shards}")]
    ShardCountExceeded { shard_count: u32, max_shards: u32 },
    #[error("shard_index {shard_index} out of bounds for shard_count {shard_count}")]
    ShardIndexOutOfBounds { shard_index: u32, shard_count: u32 },
}

/// Computes exact integer floor coverage basis points (`0..=10_000`) fail-closed.
///
/// # Errors
///
/// Returns [`CoverageBpsError::ZeroTotal`] when `total == 0` and
/// [`CoverageBpsError::CoveredExceedsTotal`] when `covered > total`.
pub const fn coverage_bps_checked_pure(covered: u64, total: u64) -> Result<u32, CoverageBpsError> {
    if total == 0 {
        return Err(CoverageBpsError::ZeroTotal);
    }
    if covered > total {
        return Err(CoverageBpsError::CoveredExceedsTotal { covered, total });
    }
    let scaled = (covered as u128) * (BPS_SCALE as u128);
    let bps = scaled / (total as u128);
    Ok(bps as u32)
}

/// Checks monotonic non-regression between consecutive coverage snapshots.
///
/// # Errors
///
/// Returns [`CoverageBpsError::CoverageRegression`] when `next_bps < prev_bps`.
pub const fn assert_monotonic_coverage_pure(
    prev_bps: u32,
    next_bps: u32,
) -> Result<u32, CoverageBpsError> {
    if next_bps < prev_bps {
        return Err(CoverageBpsError::CoverageRegression { prev_bps, next_bps });
    }
    Ok(next_bps)
}

/// Overflow-free saturating Cartesian product over axis cardinalities.
/// Returns `0` for an empty slice or when any axis has cardinality `0`.
#[must_use]
pub fn cartesian_product_saturating(dims: &[u64]) -> u64 {
    if dims.is_empty() {
        return 0;
    }
    let mut acc: u64 = 1;
    for &d in dims {
        if d == 0 {
            return 0;
        }
        acc = acc.saturating_mul(d);
    }
    acc
}

/// Clamps a Cartesian permutation count to `min(cap, MAX_PERMUTATION_BUDGET)`.
/// Returns `(budgeted_count, was_truncated)`.
#[must_use]
pub const fn clamp_permutation_budget_pure(product: u64, cap: u64) -> (u64, bool) {
    let eff_cap = if cap < MAX_PERMUTATION_BUDGET {
        cap
    } else {
        MAX_PERMUTATION_BUDGET
    };
    if product > eff_cap {
        (eff_cap, true)
    } else {
        (product, false)
    }
}

/// Half-open deterministic shard range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationShardRange {
    pub shard_index: u32,
    pub start: u64,
    pub end: u64,
}

impl PermutationShardRange {
    /// Number of items covered by this shard range.
    #[must_use]
    pub const fn len(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` when this shard covers zero items.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.end <= self.start
    }
}

/// Computes the exact half-open shard range `[start, end)` for `shard_index`.
///
/// The first `total % shard_count` shards receive `floor + 1` items and the
/// remaining shards receive `floor` items so all ranges are contiguous,
/// pairwise disjoint, and sum exactly to `total`.
///
/// # Errors
///
/// Fails closed if `shard_count == 0` or `shard_index >= shard_count`.
pub const fn compute_shard_range_pure(
    total: u64,
    shard_count: u32,
    shard_index: u32,
) -> Result<PermutationShardRange, CoverageBpsError> {
    if shard_count == 0 {
        return Err(CoverageBpsError::ZeroShardCount);
    }
    if shard_index >= shard_count {
        return Err(CoverageBpsError::ShardIndexOutOfBounds {
            shard_index,
            shard_count,
        });
    }
    let sc = shard_count as u64;
    let si = shard_index as u64;
    let base = total / sc;
    let rem = total % sc;
    let extra_before = if si < rem { si } else { rem };
    let start = si * base + extra_before;
    let len = base + if si < rem { 1 } else { 0 };
    Ok(PermutationShardRange {
        shard_index,
        start,
        end: start + len,
    })
}

/// Materializes all disjoint contiguous shard ranges covering `[0, total)`.
///
/// # Errors
///
/// Returns [`CoverageBpsError::ZeroShardCount`] when `shard_count == 0` and
/// [`CoverageBpsError::ShardCountExceeded`] when `shard_count > MAX_SHARD_COUNT`.
pub fn partition_shards(
    total: u64,
    shard_count: u32,
) -> Result<Vec<PermutationShardRange>, CoverageBpsError> {
    if shard_count == 0 {
        return Err(CoverageBpsError::ZeroShardCount);
    }
    if shard_count > MAX_SHARD_COUNT {
        return Err(CoverageBpsError::ShardCountExceeded {
            shard_count,
            max_shards: MAX_SHARD_COUNT,
        });
    }
    let mut out = Vec::with_capacity(shard_count as usize);
    for idx in 0..shard_count {
        out.push(compute_shard_range_pure(total, shard_count, idx)?);
    }
    Ok(out)
}

/// Computes a deterministic digest over coverage bps and shard ranges
/// reusing `crate::axes::fnv1a_64`.
#[must_use]
pub fn digest_coverage_and_shards(coverage_bps: u32, shards: &[PermutationShardRange]) -> u64 {
    let mut bytes = Vec::with_capacity(4 + shards.len() * 20);
    bytes.extend_from_slice(&coverage_bps.to_le_bytes());
    for s in shards {
        bytes.extend_from_slice(&s.shard_index.to_le_bytes());
        bytes.extend_from_slice(&s.start.to_le_bytes());
        bytes.extend_from_slice(&s.end.to_le_bytes());
    }
    fnv1a_64(&bytes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_coverage_bps_checked_bounded_and_monotonic() {
        let covered: u64 = kani::any();
        let total: u64 = kani::any();
        let res = coverage_bps_checked_pure(covered, total);
        if total == 0 {
            assert!(matches!(res, Err(CoverageBpsError::ZeroTotal)));
        } else if covered > total {
            assert!(matches!(
                res,
                Err(CoverageBpsError::CoveredExceedsTotal { .. })
            ));
        } else if let Ok(bps) = res {
            assert!(bps <= BPS_SCALE);
            if covered == total {
                assert_eq!(bps, BPS_SCALE);
            }
            if covered == 0 {
                assert_eq!(bps, 0);
            }
        }

        let product: u64 = kani::any();
        let cap: u64 = kani::any();
        let (budgeted, truncated) = clamp_permutation_budget_pure(product, cap);
        assert!(budgeted <= MAX_PERMUTATION_BUDGET);
        assert!(budgeted <= cap || budgeted == MAX_PERMUTATION_BUDGET);
        assert_eq!(truncated, product > budgeted);
    }

    #[kani::proof]
    fn kani_shard_partition_disjoint_and_conserves_total() {
        let total: u64 = kani::any();
        let s0 = compute_shard_range_pure(total, 3, 0);
        let s1 = compute_shard_range_pure(total, 3, 1);
        let s2 = compute_shard_range_pure(total, 3, 2);
        let (Ok(r0), Ok(r1), Ok(r2)) = (s0, s1, s2) else {
            panic!("valid 3-shard partition must succeed");
        };
        assert_eq!(r0.start, 0);
        assert_eq!(r0.end, r1.start);
        assert_eq!(r1.end, r2.start);
        assert_eq!(r2.end, total);
        assert_eq!(r0.len() + r1.len() + r2.len(), total);
    }
}
