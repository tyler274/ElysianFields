//! G146.79 E2E tests for `ef-commander-full-corpus`.
//!
//! Covers overflow-free corpus pagination, coverage BPS validation, and
//! duplicate-ID/batch-cap rejection.

#![forbid(unsafe_code)]

use ef_commander_full_corpus::{
    BPS_SCALE, CorpusIndexBoundsError, MAX_CORPUS_BATCH_LEN, clamp_corpus_page_pure,
    corpus_coverage_bps_pure, effective_batch_limit_pure, validate_unique_corpus_batch,
};

#[test]
fn full_corpus_pagination_coverage_and_uniqueness_hold() {
    assert_eq!(effective_batch_limit_pure(0), 1);
    assert_eq!(effective_batch_limit_pure(usize::MAX), MAX_CORPUS_BATCH_LEN);

    let clamped = clamp_corpus_page_pure(50, usize::MAX, usize::MAX, usize::MAX);
    assert_eq!(clamped.offset, 50);
    assert_eq!(clamped.len, 0);
    assert_eq!(clamped.end(), 50);

    let mid = clamp_corpus_page_pure(100, 75, 40, 32);
    assert_eq!(mid.offset, 75);
    assert_eq!(mid.len, 25);
    assert_eq!(mid.end(), 100);

    assert_eq!(
        corpus_coverage_bps_pure(0, 0),
        Err(CorpusIndexBoundsError::ZeroTotal)
    );
    assert_eq!(
        corpus_coverage_bps_pure(11, 10),
        Err(CorpusIndexBoundsError::CoveredExceedsTotal {
            covered: 11,
            total: 10,
        })
    );
    assert_eq!(
        corpus_coverage_bps_pure(u64::MAX, u64::MAX),
        Ok(u16::try_from(BPS_SCALE).unwrap_or(10_000))
    );
    assert_eq!(
        validate_unique_corpus_batch(&[4, 2, 4], 10),
        Err(CorpusIndexBoundsError::DuplicateEntryId { id: 4 })
    );
    assert_eq!(
        validate_unique_corpus_batch(&[1, 2, 3], 2),
        Err(CorpusIndexBoundsError::BatchTooLarge { len: 3, max: 2 })
    );
}
