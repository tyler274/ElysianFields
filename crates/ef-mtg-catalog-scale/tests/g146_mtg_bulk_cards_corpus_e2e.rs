//! G146 E2E coverage for `ef-mtg-catalog-scale`: shard routing, page range
//! overflow checks, and bps ratio clamping.

#![forbid(unsafe_code)]

use ef_mtg_catalog_scale::{
    BPS_SCALE, MAX_CATALOG_SHARDS, MAX_LOOKUP_PAGE_LEN, clamp_shard_count_pure, ratio_bps,
    route_shard_index_pure, validate_lookup_page_pure,
};

#[test]
fn catalog_scale_shard_and_page_bounds_prevent_overflow() {
    assert_eq!(clamp_shard_count_pure(0), 1);
    assert_eq!(clamp_shard_count_pure(u32::MAX), MAX_CATALOG_SHARDS);
    assert!(route_shard_index_pure(42, 0).is_err());
    assert!(route_shard_index_pure(42, 8).expect("valid shard") < 8);
    assert!(validate_lookup_page_pure(usize::MAX, 1, 100).is_err());
    assert!(validate_lookup_page_pure(0, MAX_LOOKUP_PAGE_LEN + 1, 100).is_err());
    assert!(validate_lookup_page_pure(90, 10, 100).is_ok());
    assert_eq!(ratio_bps(10, 0), 0);
    assert!(ratio_bps(10, 5) <= BPS_SCALE);
}
