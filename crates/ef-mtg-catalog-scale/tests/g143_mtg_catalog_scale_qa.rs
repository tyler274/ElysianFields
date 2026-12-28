#![forbid(unsafe_code)]
//! G143.58 QA suite for `ef-mtg-catalog-scale`: shard routing and lookup page
//! bounds, streaming AtomicCards parser safety guards, monotonic coverage ratchet
//! enforcement, and deterministic showcase reports.

use ef_mtg_catalog_scale::{
    BPS_SCALE, CatalogBoundsError, CatalogRatchet, CatalogScaleError, MAX_CACHE_CAPACITY,
    MAX_CATALOG_SHARDS, MAX_LOOKUP_PAGE_LEN, MIN_CACHE_CAPACITY, RatchetMetrics,
    clamp_cache_capacity_pure, clamp_default_cache_capacity_pure, clamp_shard_count_pure,
    enforce_ratchet, evaluate_ratchet, load_atomic_cards_file_if_present, parse_atomic_cards_slice,
    parse_ratchet_json, ratio_bps, route_shard_index_clamped_pure, route_shard_index_pure,
    run_28k_catalog_audit_showcase, shard_load_share_bps_pure, slice_lookup_page_clamped_pure,
    validate_lookup_page_pure,
};

#[test]
fn shard_routing_cache_caps_and_lookup_pages_fail_closed() {
    assert_eq!(clamp_shard_count_pure(0), 1);
    assert_eq!(clamp_shard_count_pure(u32::MAX), MAX_CATALOG_SHARDS);
    assert_eq!(
        route_shard_index_pure(42, 0),
        Err(CatalogBoundsError::InvalidShardCount { shard_count: 0 })
    );
    assert_eq!(
        route_shard_index_pure(42, MAX_CATALOG_SHARDS + 1),
        Err(CatalogBoundsError::InvalidShardCount {
            shard_count: MAX_CATALOG_SHARDS + 1
        })
    );
    assert!(route_shard_index_clamped_pure(999_999, 0) < 1);
    assert!(route_shard_index_clamped_pure(999_999, 9999) < MAX_CATALOG_SHARDS);

    assert_eq!(clamp_default_cache_capacity_pure(0), MIN_CACHE_CAPACITY);
    assert_eq!(
        clamp_default_cache_capacity_pure(usize::MAX),
        MAX_CACHE_CAPACITY
    );
    // Inverted subrange clamps safely without panicking.
    assert_eq!(clamp_cache_capacity_pure(500, 1_000, 200), 200);

    assert_eq!(
        validate_lookup_page_pure(0, MAX_LOOKUP_PAGE_LEN + 1, 100_000),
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
        validate_lookup_page_pure(10, 5, 14),
        Err(CatalogBoundsError::PageOutOfBounds {
            offset: 10,
            len: 5,
            total: 14,
        })
    );
    let clamped = slice_lookup_page_clamped_pure(100, 5_000, 120);
    assert_eq!(clamped.offset, 100);
    assert_eq!(clamped.len, 20);
    assert_eq!(clamped.end_checked(), Some(120));

    assert_eq!(shard_load_share_bps_pure(50, 0), 0);
    assert_eq!(shard_load_share_bps_pure(200, 100), BPS_SCALE);
    assert_eq!(shard_load_share_bps_pure(1, 4), BPS_SCALE / 4);
}

#[test]
fn streaming_parser_rejects_malformed_atomic_cards_payloads() {
    let missing_data = br#"{"meta":{"version":"5.0"}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(missing_data, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let dup_data = br#"{"data":{},"data":{}}"#;
    assert!(matches!(
        parse_atomic_cards_slice(dup_data, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let trailing_comma = br#"{"data":{},}"#;
    assert!(matches!(
        parse_atomic_cards_slice(trailing_comma, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    let trailing_bytes = br#"{"data":{}} garbage"#;
    assert!(matches!(
        parse_atomic_cards_slice(trailing_bytes, |_| Ok(())),
        Err(CatalogScaleError::InvalidStream { .. })
    ));

    // Optional missing file returns Ok(None) offline.
    let absent =
        load_atomic_cards_file_if_present("nonexistent_offline_atomic_cards.json", |_| Ok(()))
            .expect("absent optional file");
    assert!(absent.is_none());
}

#[test]
fn ratchet_enforcement_and_showcase_report_are_fail_closed_and_deterministic() {
    assert_eq!(ratio_bps(1, 0), 0);
    assert_eq!(ratio_bps(5, 2), BPS_SCALE);

    let bad_schema = r#"{"schema_version":0,"total_cards_audited":10,"layouts_covered":1,"families_covered":1,"min_clean_parse_bps":1000,"min_synthesized_bps":1000,"outlier_worklist_cap":5}"#;
    assert!(matches!(
        parse_ratchet_json(bad_schema),
        Err(CatalogScaleError::InvalidRatchet { .. })
    ));

    let ratchet = CatalogRatchet {
        schema_version: 1,
        total_cards_audited: 100,
        layouts_covered: 10,
        families_covered: 5,
        min_clean_parse_bps: 9_000,
        min_synthesized_bps: 8_000,
        outlier_worklist_cap: 4,
    };
    let failing = RatchetMetrics {
        total_cards_audited: 99,
        layouts_covered: 9,
        families_covered: 4,
        clean_parse_bps: 8_500,
        synthesized_bps: 7_500,
        outlier_worklist_groups: 5,
    };
    let eval = evaluate_ratchet(&ratchet, &failing);
    assert!(!eval.passed);
    assert_eq!(eval.violations.len(), 6);
    assert!(matches!(
        enforce_ratchet(&ratchet, &failing),
        Err(CatalogScaleError::RatchetRegression { .. })
    ));

    let r1 = run_28k_catalog_audit_showcase();
    let r2 = run_28k_catalog_audit_showcase();
    assert_eq!(r1.ratchet_result.passed, r2.ratchet_result.passed);
    assert_eq!(r1.total_cards_audited, r2.total_cards_audited);
    assert_eq!(r1.chunk_digests, r2.chunk_digests);
    assert!(r1.ratchet_result.passed);
}
