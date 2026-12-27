use ef_mtg_bulk::{
    BULK_BOUNDS_KANI_HARNESS_COUNT, BulkBoundsError, BulkChunkAccounting, BulkChunkDisposition,
    DEFAULT_BULK_CHUNK_SIZE, MAX_BULK_CHUNK_SIZE, MIN_BULK_CHUNK_SIZE, clamp_bulk_chunk_size_pure,
    slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};

#[test]
fn chunk_slicing_clamps_and_guards_overflow() {
    assert_eq!(BULK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_bulk_chunk_size_pure(0), MIN_BULK_CHUNK_SIZE);
    assert_eq!(clamp_bulk_chunk_size_pure(usize::MAX), MAX_BULK_CHUNK_SIZE);

    let slice = slice_bulk_catalog_chunk_pure(100, 80, DEFAULT_BULK_CHUNK_SIZE);
    assert_eq!(slice.offset, 80);
    assert_eq!(slice.len, 20);
    assert_eq!(slice.end_offset(), 100);
    assert!(slice.is_within_bounds());

    let past_end = slice_bulk_catalog_chunk_pure(100, 500, 32);
    assert_eq!(past_end.offset, 100);
    assert_eq!(past_end.len, 0);
    assert!(past_end.is_within_bounds());

    assert_eq!(
        slice_chunk_checked_pure(10, usize::MAX, 1),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert_eq!(
        slice_chunk_checked_pure(10, 6, 5),
        Err(BulkBoundsError::ChunkOutOfBounds)
    );
    assert!(slice_chunk_checked_pure(10, 6, 4).is_ok());
}

#[test]
fn chunk_accounting_conserves_totals_and_fails_closed_on_overflow() {
    let mut acct = BulkChunkAccounting::default();
    acct = acct
        .step_checked(BulkChunkDisposition::Processed)
        .expect("processed step");
    acct = acct
        .step_checked(BulkChunkDisposition::Processed)
        .expect("processed step");
    acct = acct
        .step_checked(BulkChunkDisposition::Skipped)
        .expect("skipped step");
    acct = acct
        .step_checked(BulkChunkDisposition::Rejected)
        .expect("rejected step");

    assert_eq!(acct.processed, 2);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.rejected, 1);
    assert!(acct.is_conserved(4));

    let maxed = BulkChunkAccounting {
        processed: u32::MAX,
        skipped: 0,
        rejected: 0,
    };
    assert_eq!(
        maxed.step_checked(BulkChunkDisposition::Processed),
        Err(BulkBoundsError::CounterOverflow)
    );
}
