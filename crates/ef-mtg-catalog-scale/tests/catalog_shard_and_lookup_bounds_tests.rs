//! Integration tests for shard routing index bounds, lookup page slicing,
//! and cache capacity clamping in `ef-mtg-catalog-scale`.

use ef_mtg_catalog_scale::{
    BPS_SCALE, CANONICAL_CHUNK_SIZE, CANONICAL_TOTAL_CARDS,
    CATALOG_SCALE_BOUNDS_KANI_HARNESS_COUNT, CatalogBoundsError, DEFAULT_CACHE_CAPACITY,
    DEFAULT_CATALOG_SHARDS, MAX_CACHE_CAPACITY, MAX_CATALOG_SHARDS, MAX_LOOKUP_PAGE_LEN,
    MIN_CACHE_CAPACITY, PageRange, clamp_cache_capacity_pure, clamp_default_cache_capacity_pure,
    clamp_shard_count_pure, route_shard_index_clamped_pure, route_shard_index_pure,
    shard_load_share_bps_pure, slice_lookup_page_clamped_pure, validate_lookup_page_pure,
};

#[test]
fn shard_routing_and_cache_capacity_enforce_bounds() {
    assert_eq!(CATALOG_SCALE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(DEFAULT_CACHE_CAPACITY, CANONICAL_CHUNK_SIZE);
    assert_eq!(clamp_shard_count_pure(0), 1);
    assert_eq!(clamp_shard_count_pure(DEFAULT_CATALOG_SHARDS), 16);
    assert_eq!(clamp_shard_count_pure(9_999), MAX_CATALOG_SHARDS);

    assert_eq!(
        route_shard_index_pure(42, 0),
        Err(CatalogBoundsError::InvalidShardCount { shard_count: 0 })
    );
    assert_eq!(
        route_shard_index_pure(42, MAX_CATALOG_SHARDS + 1),
        Err(CatalogBoundsError::InvalidShardCount {
            shard_count: MAX_CATALOG_SHARDS + 1,
        })
    );
    assert_eq!(route_shard_index_pure(17, 16), Ok(1));
    assert!(route_shard_index_clamped_pure(u64::MAX, 0) < 1);

    assert_eq!(clamp_default_cache_capacity_pure(0), MIN_CACHE_CAPACITY);
    assert_eq!(
        clamp_default_cache_capacity_pure(CANONICAL_CHUNK_SIZE),
        CANONICAL_CHUNK_SIZE
    );
    assert_eq!(
        clamp_default_cache_capacity_pure(usize::MAX),
        MAX_CACHE_CAPACITY
    );
    assert_eq!(clamp_cache_capacity_pure(500, 1_000, 200), 200);
}

#[test]
fn lookup_pages_and_shard_shares_are_overflow_safe() {
    assert_eq!(
        validate_lookup_page_pure(0, CANONICAL_CHUNK_SIZE, CANONICAL_TOTAL_CARDS),
        Ok(PageRange {
            offset: 0,
            len: CANONICAL_CHUNK_SIZE,
        })
    );
    assert_eq!(
        validate_lookup_page_pure(0, MAX_LOOKUP_PAGE_LEN + 1, CANONICAL_TOTAL_CARDS),
        Err(CatalogBoundsError::PageLengthExceeded {
            len: MAX_LOOKUP_PAGE_LEN + 1,
            max_len: MAX_LOOKUP_PAGE_LEN,
        })
    );
    assert_eq!(
        validate_lookup_page_pure(usize::MAX, 1, usize::MAX),
        Err(CatalogBoundsError::PageRangeOverflow)
    );
    assert_eq!(
        validate_lookup_page_pure(CANONICAL_TOTAL_CARDS - 10, 20, CANONICAL_TOTAL_CARDS),
        Err(CatalogBoundsError::PageOutOfBounds {
            offset: CANONICAL_TOTAL_CARDS - 10,
            len: 20,
            total: CANONICAL_TOTAL_CARDS,
        })
    );

    assert_eq!(
        slice_lookup_page_clamped_pure(CANONICAL_TOTAL_CARDS + 5, 100, CANONICAL_TOTAL_CARDS),
        PageRange {
            offset: CANONICAL_TOTAL_CARDS,
            len: 0,
        }
    );
    assert_eq!(
        slice_lookup_page_clamped_pure(CANONICAL_TOTAL_CARDS - 10, 100, CANONICAL_TOTAL_CARDS),
        PageRange {
            offset: CANONICAL_TOTAL_CARDS - 10,
            len: 10,
        }
    );

    assert_eq!(shard_load_share_bps_pure(0, 0), 0);
    assert_eq!(shard_load_share_bps_pure(100, 0), 0);
    assert_eq!(
        shard_load_share_bps_pure(7_000, CANONICAL_TOTAL_CARDS as u64),
        2_500
    );
    assert_eq!(shard_load_share_bps_pure(u64::MAX, 4), BPS_SCALE);
}
