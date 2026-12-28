#![forbid(unsafe_code)]

use ef_mtg_catalog_scale::{
    BPS_SCALE, CatalogBoundsError, CatalogRatchet, MAX_CACHE_CAPACITY, MAX_CATALOG_SHARDS,
    MAX_LOOKUP_PAGE_LEN, MIN_CACHE_CAPACITY, RatchetMetrics, clamp_cache_capacity_pure,
    clamp_default_cache_capacity_pure, clamp_shard_count_pure, evaluate_ratchet, ratio_bps,
    route_shard_index_clamped_pure, route_shard_index_pure, run_28k_catalog_audit_showcase,
    shard_load_share_bps_pure, slice_lookup_page_clamped_pure, validate_lookup_page_pure,
};

#[test]
fn shard_routing_lookup_pages_and_cache_caps_never_overflow() {
    assert_eq!(clamp_shard_count_pure(0), 1);
    assert_eq!(clamp_shard_count_pure(u32::MAX), MAX_CATALOG_SHARDS);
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
    assert!(route_shard_index_clamped_pure(u64::MAX, 0) < 1);
    assert!(route_shard_index_clamped_pure(u64::MAX, u32::MAX) < MAX_CATALOG_SHARDS);

    assert_eq!(clamp_default_cache_capacity_pure(0), MIN_CACHE_CAPACITY);
    assert_eq!(
        clamp_default_cache_capacity_pure(usize::MAX),
        MAX_CACHE_CAPACITY
    );
    assert_eq!(clamp_cache_capacity_pure(100, 50, 20), 20);

    assert_eq!(
        validate_lookup_page_pure(usize::MAX, 1, usize::MAX),
        Err(CatalogBoundsError::PageRangeOverflow)
    );
    assert_eq!(
        validate_lookup_page_pure(0, MAX_LOOKUP_PAGE_LEN + 1, usize::MAX),
        Err(CatalogBoundsError::PageLengthExceeded {
            len: MAX_LOOKUP_PAGE_LEN + 1,
            max_len: MAX_LOOKUP_PAGE_LEN,
        })
    );
    let clamped = slice_lookup_page_clamped_pure(usize::MAX, usize::MAX, 100);
    assert_eq!(clamped.offset, 100);
    assert_eq!(clamped.len, 0);

    assert_eq!(shard_load_share_bps_pure(50, 0), 0);
    assert_eq!(shard_load_share_bps_pure(u64::MAX, 100), BPS_SCALE);
    assert_eq!(ratio_bps(10, 0), 0);
    assert_eq!(ratio_bps(usize::MAX, 1), BPS_SCALE);
}

#[test]
fn ratchet_evaluation_fails_closed_and_showcase_digest_is_deterministic() {
    let ratchet = CatalogRatchet {
        schema_version: 1,
        total_cards_audited: 100,
        layouts_covered: 23,
        families_covered: 12,
        min_clean_parse_bps: 9_000,
        min_synthesized_bps: 8_000,
        outlier_worklist_cap: 10,
    };
    let bad = RatchetMetrics {
        total_cards_audited: 99,
        layouts_covered: 22,
        families_covered: 11,
        clean_parse_bps: BPS_SCALE + 1,
        synthesized_bps: BPS_SCALE + 1,
        outlier_worklist_groups: 11,
    };
    let check = evaluate_ratchet(&ratchet, &bad);
    assert!(!check.passed);
    assert!(!check.violations.is_empty());

    let a = run_28k_catalog_audit_showcase();
    let b = run_28k_catalog_audit_showcase();
    assert_eq!(a.chunk_digests, b.chunk_digests);
    assert_eq!(a.total_cards_audited, b.total_cards_audited);
}
