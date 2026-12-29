//! G146 E2E coverage for `ef-mtg-bulk`: chunk-size clamping and overflow-safe
//! chunk slicing bounds.

#![forbid(unsafe_code)]

use ef_mtg_bulk::{
    MAX_BULK_CHUNK_SIZE, MIN_BULK_CHUNK_SIZE, clamp_bulk_chunk_size_pure,
    slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};

#[test]
fn bulk_chunk_bounds_prevent_overflow_and_clamp_size() {
    assert_eq!(clamp_bulk_chunk_size_pure(0), MIN_BULK_CHUNK_SIZE);
    assert_eq!(clamp_bulk_chunk_size_pure(usize::MAX), MAX_BULK_CHUNK_SIZE);

    let slice = slice_bulk_catalog_chunk_pure(100, usize::MAX, 50);
    assert_eq!(slice.len, 0);
    assert!(slice_chunk_checked_pure(100, usize::MAX, 1).is_err());
    assert!(slice_chunk_checked_pure(100, 90, 11).is_err());
    assert!(slice_chunk_checked_pure(100, 90, 10).is_ok());
}
