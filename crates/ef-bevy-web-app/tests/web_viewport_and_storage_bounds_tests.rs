//! Integration tests for `ef_bevy_web_app::web_viewport_and_storage_bounds`.

use ef_bevy_web_app::{
    BEVY_WEB_APP_BOUNDS_KANI_HARNESS_COUNT, DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_QUOTA_BYTES,
    MAX_WEB_VIEWPORT_DIM, MIN_CANVAS_WIDTH, MIN_WEB_VIEWPORT_DIM, WebStorageQuotaLedger,
    WebViewportDims, WebViewportStorageError, clamp_storage_quota_bytes, clamp_web_viewport_dim,
    validate_storage_ledger,
};

#[test]
fn web_viewport_clamping_and_validation_hold() {
    assert_eq!(BEVY_WEB_APP_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_WEB_VIEWPORT_DIM, MIN_CANVAS_WIDTH);
    assert_eq!(clamp_web_viewport_dim(0), MIN_WEB_VIEWPORT_DIM);
    assert_eq!(clamp_web_viewport_dim(u32::MAX), MAX_WEB_VIEWPORT_DIM);

    let clamped = WebViewportDims::clamped(100, 99_999);
    assert_eq!(clamped.width, MIN_WEB_VIEWPORT_DIM);
    assert_eq!(clamped.height, MAX_WEB_VIEWPORT_DIM);
    assert_eq!(
        clamped.pixel_count_u64(),
        u64::from(MIN_WEB_VIEWPORT_DIM) * u64::from(MAX_WEB_VIEWPORT_DIM)
    );

    assert_eq!(
        WebViewportDims::validate(319, 720),
        Err(WebViewportStorageError::ViewportDimensionOutOfRange {
            width: 319,
            height: 720,
        })
    );
    assert!(WebViewportDims::validate(1_280, 720).is_ok());
}

#[test]
fn storage_quota_ledger_enforces_exact_used_free_conservation() {
    assert_eq!(clamp_storage_quota_bytes(u64::MAX), MAX_STORAGE_QUOTA_BYTES);

    let ledger = WebStorageQuotaLedger::new(DEFAULT_STORAGE_QUOTA_BYTES);
    assert!(ledger.is_conserved());
    assert_eq!(ledger.used_bytes, 0);
    assert_eq!(ledger.free_bytes, DEFAULT_STORAGE_QUOTA_BYTES);

    let after_write = ledger.write_bytes(1_024).expect("write fits");
    assert_eq!(after_write.used_bytes, 1_024);
    assert_eq!(after_write.free_bytes, DEFAULT_STORAGE_QUOTA_BYTES - 1_024);
    assert!(after_write.is_conserved());

    assert_eq!(
        after_write.write_bytes(DEFAULT_STORAGE_QUOTA_BYTES),
        Err(WebViewportStorageError::StorageInsufficientSpace {
            requested_bytes: DEFAULT_STORAGE_QUOTA_BYTES,
            free_bytes: DEFAULT_STORAGE_QUOTA_BYTES - 1_024,
        })
    );
    assert_eq!(
        after_write.free_bytes_checked(2_048),
        Err(WebViewportStorageError::StorageReleaseUnderflow {
            release_bytes: 2_048,
            used_bytes: 1_024,
        })
    );

    let after_free = after_write.free_bytes_checked(512).expect("release fits");
    assert_eq!(after_free.used_bytes, 512);
    assert_eq!(after_free.free_bytes, DEFAULT_STORAGE_QUOTA_BYTES - 512);
    assert!(after_free.is_conserved());

    assert_eq!(
        validate_storage_ledger(1, 2, 4),
        Err(WebViewportStorageError::StorageConservationMismatch {
            used_bytes: 1,
            free_bytes: 2,
            quota_bytes: 4,
        })
    );
    assert_eq!(
        validate_storage_ledger(0, MAX_STORAGE_QUOTA_BYTES + 1, MAX_STORAGE_QUOTA_BYTES + 1),
        Err(WebViewportStorageError::StorageQuotaExceeded {
            requested_bytes: MAX_STORAGE_QUOTA_BYTES + 1,
            max_quota_bytes: MAX_STORAGE_QUOTA_BYTES,
        })
    );
}
