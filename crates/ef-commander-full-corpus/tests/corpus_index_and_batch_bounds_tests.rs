use ef_commander_full_corpus::corpus_index_and_batch_bounds::{
    CORPUS_BOUNDS_KANI_HARNESS_COUNT, CorpusIndexBoundsError, MAX_CORPUS_BATCH_LEN,
    clamp_corpus_page_pure, corpus_coverage_bps_pure, validate_unique_corpus_batch,
};
use ef_commander_full_corpus::ratchet::BPS_SCALE;

#[test]
fn corpus_page_clamping_and_coverage_bps_stay_exact() {
    assert_eq!(CORPUS_BOUNDS_KANI_HARNESS_COUNT, 2);

    let p1 = clamp_corpus_page_pure(100, 90, 50, 64);
    assert_eq!(p1.offset, 90);
    assert_eq!(p1.len, 10);
    assert_eq!(p1.end(), 100);

    let p2 = clamp_corpus_page_pure(100, usize::MAX, usize::MAX, usize::MAX);
    assert_eq!(p2.offset, 100);
    assert_eq!(p2.len, 0);
    assert_eq!(p2.end(), 100);

    let p3 = clamp_corpus_page_pure(1_000, 10, 900, 1_000);
    assert_eq!(p3.len, MAX_CORPUS_BATCH_LEN);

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
    assert_eq!(corpus_coverage_bps_pure(0, 100), Ok(0));
    assert_eq!(corpus_coverage_bps_pure(1, 2), Ok((BPS_SCALE / 2) as u16));
    assert_eq!(corpus_coverage_bps_pure(100, 100), Ok(BPS_SCALE as u16));
}

#[test]
fn unique_corpus_batch_rejects_duplicates_and_oversized_batches() {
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
