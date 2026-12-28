#![forbid(unsafe_code)]

use ef_commander_full_corpus::{
    BPS_SCALE, CorpusIndexBoundsError, MAX_CORPUS_BATCH_LEN, clamp_corpus_page_pure,
    corpus_coverage_bps_pure, effective_batch_limit_pure, validate_unique_corpus_batch,
};

#[test]
fn g144_corpus_pagination_coverage_and_uniqueness_bounds() {
    assert_eq!(effective_batch_limit_pure(0), 1);
    assert_eq!(effective_batch_limit_pure(usize::MAX), MAX_CORPUS_BATCH_LEN);

    let slice = clamp_corpus_page_pure(100, usize::MAX, usize::MAX, usize::MAX);
    assert_eq!(slice.offset, 100);
    assert_eq!(slice.len, 0);
    assert!(slice.end() <= slice.total);

    let mid = clamp_corpus_page_pure(100, 80, 50, 32);
    assert_eq!(mid.offset, 80);
    assert_eq!(mid.len, 20);
    assert_eq!(mid.end(), 100);

    assert_eq!(
        corpus_coverage_bps_pure(0, 0),
        Err(CorpusIndexBoundsError::ZeroTotal)
    );
    assert_eq!(
        corpus_coverage_bps_pure(11, 10),
        Err(CorpusIndexBoundsError::CoveredExceedsTotal {
            covered: 11,
            total: 10
        })
    );
    assert_eq!(
        corpus_coverage_bps_pure(10, 10),
        Ok(u16::try_from(BPS_SCALE).unwrap_or(10_000))
    );

    assert_eq!(validate_unique_corpus_batch(&[1, 2, 3], 10), Ok(3));
    assert_eq!(
        validate_unique_corpus_batch(&[1, 2, 1], 10),
        Err(CorpusIndexBoundsError::DuplicateEntryId { id: 1 })
    );
    assert_eq!(
        validate_unique_corpus_batch(&[1, 2, 3], 2),
        Err(CorpusIndexBoundsError::BatchTooLarge { len: 3, max: 2 })
    );
}
