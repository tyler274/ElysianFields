#![forbid(unsafe_code)]

use m1_web_delivery::subpath::MOUNT_PREFIX;
use m1_web_delivery::{
    DEFAULT_BUNDLE_CHUNK_BYTES, DEFAULT_CACHE_TTL_SECONDS, MAX_BUNDLE_CHUNK_BYTES,
    MAX_CACHE_TTL_SECONDS, MAX_WASM_BUNDLE_BYTES, MIN_BUNDLE_CHUNK_BYTES,
    WEB_DELIVERY_BOUNDS_KANI_HARNESS_COUNT, WEB_DELIVERY_MOUNT_PREFIX, WebDeliveryBoundsError,
    clamp_bundle_chunk_bytes_pure, clamp_cache_ttl_seconds_pure, clamp_wasm_bundle_bytes_pure,
    compute_bundle_chunk_count_checked_pure, compute_bundle_chunk_count_clamped_pure,
    validate_cache_ttl_seconds_pure, validate_wasm_bundle_bytes_pure,
};

#[test]
fn wasm_bundle_budget_and_cache_ttl_clamp_and_validate() {
    assert_eq!(WEB_DELIVERY_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(WEB_DELIVERY_MOUNT_PREFIX, MOUNT_PREFIX);

    assert_eq!(
        clamp_wasm_bundle_bytes_pure(u64::MAX),
        MAX_WASM_BUNDLE_BYTES
    );
    assert_eq!(clamp_wasm_bundle_bytes_pure(0), 0);
    assert_eq!(
        validate_wasm_bundle_bytes_pure(MAX_WASM_BUNDLE_BYTES),
        Ok(MAX_WASM_BUNDLE_BYTES)
    );
    assert_eq!(
        validate_wasm_bundle_bytes_pure(MAX_WASM_BUNDLE_BYTES + 1),
        Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes: MAX_WASM_BUNDLE_BYTES + 1,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        })
    );

    assert_eq!(
        clamp_cache_ttl_seconds_pure(u32::MAX),
        MAX_CACHE_TTL_SECONDS
    );
    assert_eq!(
        clamp_cache_ttl_seconds_pure(DEFAULT_CACHE_TTL_SECONDS),
        DEFAULT_CACHE_TTL_SECONDS
    );
    assert_eq!(
        validate_cache_ttl_seconds_pure(MAX_CACHE_TTL_SECONDS + 1),
        Err(WebDeliveryBoundsError::InvalidCacheTtlSeconds {
            requested: MAX_CACHE_TTL_SECONDS + 1,
            max: MAX_CACHE_TTL_SECONDS,
        })
    );
    assert_eq!(validate_cache_ttl_seconds_pure(0), Ok(0));
}

#[test]
fn bundle_chunk_count_sizing_is_exact_and_bounded() {
    assert_eq!(clamp_bundle_chunk_bytes_pure(0), MIN_BUNDLE_CHUNK_BYTES);
    assert_eq!(
        clamp_bundle_chunk_bytes_pure(u64::MAX),
        MAX_BUNDLE_CHUNK_BYTES
    );

    assert_eq!(
        compute_bundle_chunk_count_checked_pure(0, DEFAULT_BUNDLE_CHUNK_BYTES),
        Ok(0)
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(
            DEFAULT_BUNDLE_CHUNK_BYTES,
            DEFAULT_BUNDLE_CHUNK_BYTES
        ),
        Ok(1)
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(
            DEFAULT_BUNDLE_CHUNK_BYTES + 1,
            DEFAULT_BUNDLE_CHUNK_BYTES
        ),
        Ok(2)
    );
    assert_eq!(
        compute_bundle_chunk_count_clamped_pure(u64::MAX, 0),
        MAX_WASM_BUNDLE_BYTES / MIN_BUNDLE_CHUNK_BYTES
    );

    assert_eq!(
        compute_bundle_chunk_count_checked_pure(1_024, MIN_BUNDLE_CHUNK_BYTES - 1),
        Err(WebDeliveryBoundsError::InvalidChunkSizeBytes {
            requested: MIN_BUNDLE_CHUNK_BYTES - 1,
            min: MIN_BUNDLE_CHUNK_BYTES,
            max: MAX_BUNDLE_CHUNK_BYTES,
        })
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(
            MAX_WASM_BUNDLE_BYTES + 1,
            DEFAULT_BUNDLE_CHUNK_BYTES
        ),
        Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes: MAX_WASM_BUNDLE_BYTES + 1,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        })
    );
}
