//! Pure-integer corpus pagination/index clamping (`offset + len <= total`),
//! exact coverage basis-point math (`0..=10_000` bps), and fail-closed
//! duplicate-entry rejection.
//!
//! Reuses [`BPS_SCALE`]. Zero Bevy, zero floats, zero unordered maps, zero
//! wall-clock calls, zero RNG, zero local hash helpers, and
//! `wasm32-unknown-unknown`-clean.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ratchet::BPS_SCALE;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const CORPUS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Hard ceiling for a single corpus page/batch slice.
pub const MAX_CORPUS_BATCH_LEN: usize = 512;

/// Errors emitted by corpus pagination, coverage, and uniqueness guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CorpusIndexBoundsError {
    /// Coverage denominator must be strictly positive.
    #[error("corpus total count must be greater than zero")]
    ZeroTotal,

    /// Covered entry count exceeded the total corpus count.
    #[error("covered count {covered} exceeds total corpus count {total}")]
    CoveredExceedsTotal {
        /// Covered item count.
        covered: u64,
        /// Total item count.
        total: u64,
    },

    /// Requested batch length exceeded the configured maximum.
    #[error("corpus batch length {len} exceeds maximum {max}")]
    BatchTooLarge {
        /// Supplied batch length.
        len: usize,
        /// Effective batch limit.
        max: usize,
    },

    /// Duplicate entry identifier encountered in a corpus batch.
    #[error("duplicate corpus entry id {id}")]
    DuplicateEntryId {
        /// Repeated identifier.
        id: u64,
    },
}

/// Bounded half-open slice `[offset, offset + len)` inside `0..total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusPageSlice {
    /// Inclusive start index (`<= total`).
    pub offset: usize,
    /// Clamped page item count (`<= max_batch_len` and `<= total - offset`).
    pub len: usize,
    /// Total corpus item count.
    pub total: usize,
}

impl CorpusPageSlice {
    /// Exclusive end index (`offset + len <= total`).
    #[must_use]
    pub const fn end(self) -> usize {
        self.offset.saturating_add(self.len)
    }
}

/// Clamps a requested batch ceiling into `1..=MAX_CORPUS_BATCH_LEN`.
#[must_use]
pub const fn effective_batch_limit_pure(max_batch_len: usize) -> usize {
    if max_batch_len == 0 {
        1
    } else if max_batch_len > MAX_CORPUS_BATCH_LEN {
        MAX_CORPUS_BATCH_LEN
    } else {
        max_batch_len
    }
}

/// Clamps `(requested_offset, requested_len)` to a guaranteed in-bounds
/// [`CorpusPageSlice`] satisfying `offset + len <= total`.
#[must_use]
pub const fn clamp_corpus_page_pure(
    total: usize,
    requested_offset: usize,
    requested_len: usize,
    max_batch_len: usize,
) -> CorpusPageSlice {
    let eff_max = effective_batch_limit_pure(max_batch_len);
    let offset = if requested_offset > total {
        total
    } else {
        requested_offset
    };
    let remaining = total - offset;
    let capped_req = if requested_len > eff_max {
        eff_max
    } else {
        requested_len
    };
    let len = if capped_req > remaining {
        remaining
    } else {
        capped_req
    };
    CorpusPageSlice { offset, len, total }
}

/// Computes exact floored coverage basis points in `0..=BPS_SCALE`, failing
/// closed on `total == 0` or `covered > total`.
pub const fn corpus_coverage_bps_pure(
    covered: u64,
    total: u64,
) -> Result<u16, CorpusIndexBoundsError> {
    if total == 0 {
        return Err(CorpusIndexBoundsError::ZeroTotal);
    }
    if covered > total {
        return Err(CorpusIndexBoundsError::CoveredExceedsTotal { covered, total });
    }
    let scaled = ((covered as u128) * (BPS_SCALE as u128)) / (total as u128);
    Ok(scaled as u16)
}

/// Verifies a corpus batch fits within `effective_batch_limit_pure(max_batch_len)`
/// and contains strictly unique identifiers (`BTreeSet`, zero unordered maps).
pub fn validate_unique_corpus_batch(
    ids: &[u64],
    max_batch_len: usize,
) -> Result<usize, CorpusIndexBoundsError> {
    let eff_max = effective_batch_limit_pure(max_batch_len);
    if ids.len() > eff_max {
        return Err(CorpusIndexBoundsError::BatchTooLarge {
            len: ids.len(),
            max: eff_max,
        });
    }
    let mut seen = BTreeSet::new();
    for &id in ids {
        if !seen.insert(id) {
            return Err(CorpusIndexBoundsError::DuplicateEntryId { id });
        }
    }
    Ok(seen.len())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_corpus_page_slice_never_overflows_or_exceeds_total() {
        let total = kani::any::<usize>();
        let req_offset = kani::any::<usize>();
        let req_len = kani::any::<usize>();
        let max_batch = kani::any::<usize>();

        let eff_max = effective_batch_limit_pure(max_batch);
        let page = clamp_corpus_page_pure(total, req_offset, req_len, max_batch);
        assert!(page.offset <= page.total);
        assert!(page.len <= eff_max);
        assert!((page.offset as u128) + (page.len as u128) <= (page.total as u128));
        assert_eq!(page.end(), page.offset + page.len);
    }

    #[kani::proof]
    fn prove_corpus_coverage_bps_exact_and_bounded() {
        let covered = kani::any::<u64>();
        let total = kani::any::<u64>();
        let res = corpus_coverage_bps_pure(covered, total);
        let valid = total > 0 && covered <= total;
        assert_eq!(res.is_ok(), valid);
        if let Ok(bps) = res {
            assert!(bps <= BPS_SCALE as u16);
            if covered == 0 {
                assert_eq!(bps, 0);
            }
            if covered == total {
                assert_eq!(bps, BPS_SCALE as u16);
            }
        }
    }
}
