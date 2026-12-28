//! Integration tests for `ef_extension::extension_manifest_and_quota_bounds`.

use ef_extension::{
    ChromeStorageArea, DEFAULT_FUEL_QUOTA, DEFAULT_MEMORY_QUOTA_BYTES, EXPECTED_POPUP_LOCALE_COUNT,
    EXPECTED_POPUP_RTL_LOCALE_COUNT, EXTENSION_BOUNDS_KANI_HARNESS_COUNT, ExtensionApiVersion,
    ExtensionQuotaError, KNOWN_EXTENSION_PERMISSIONS_MASK, MAX_FUEL_QUOTA, MAX_MEMORY_QUOTA_BYTES,
    MAX_POPUP_BUNDLE_BYTES, MIN_FUEL_QUOTA, MIN_MEMORY_QUOTA_BYTES, MV3_MANIFEST_VERSION,
    MV3_POPUP_MAX_BYTES, MV3_POPUP_STRICT_UNCOMPRESSED_BYTES, PERM_ACTIVE_TAB, PERM_ALARMS,
    PERM_BILLING_REDACTION, PERM_LOCAL_HASH_TRIAGE, PERM_OFFLINE_WASM, PERM_OPTIONAL_HOST_ACCESS,
    PERM_SESSION_STORAGE, POPUP_REQUIRED_LOCALES, POPUP_RTL_LOCALES,
    REQUIRED_SECURITY_PERMISSIONS_MASK, STRICT_POPUP_BUNDLE_BYTES, check_api_version_compatibility,
    check_api_version_monotonic, clamp_extension_quotas, clamp_fuel_quota,
    clamp_memory_quota_bytes, clamp_popup_budget_bytes, validate_extension_manifest_bounds,
    validate_permission_mask, validate_security_permissions, validate_storage_area,
};

#[test]
fn permission_bitmask_rejects_unknown_bits_and_missing_security_bits() {
    assert_eq!(EXTENSION_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(validate_permission_mask(0), Ok(0));
    assert_eq!(
        validate_permission_mask(KNOWN_EXTENSION_PERMISSIONS_MASK),
        Ok(KNOWN_EXTENSION_PERMISSIONS_MASK)
    );

    let unknown = (1u32 << 8) | (1u32 << 31);
    assert_eq!(
        validate_permission_mask(REQUIRED_SECURITY_PERMISSIONS_MASK | unknown),
        Err(ExtensionQuotaError::UnknownPermissionBits {
            unknown_bits: unknown,
        })
    );

    assert_eq!(
        validate_security_permissions(PERM_ACTIVE_TAB | PERM_ALARMS),
        Err(ExtensionQuotaError::MissingRequiredSecurityPermission {
            missing_bits: REQUIRED_SECURITY_PERMISSIONS_MASK,
        })
    );
    assert_eq!(
        validate_security_permissions(PERM_SESSION_STORAGE),
        Err(ExtensionQuotaError::MissingRequiredSecurityPermission {
            missing_bits: PERM_BILLING_REDACTION,
        })
    );
    assert_eq!(
        validate_security_permissions(
            PERM_SESSION_STORAGE
                | PERM_BILLING_REDACTION
                | PERM_OPTIONAL_HOST_ACCESS
                | PERM_LOCAL_HASH_TRIAGE
                | PERM_OFFLINE_WASM
        ),
        Ok(PERM_SESSION_STORAGE
            | PERM_BILLING_REDACTION
            | PERM_OPTIONAL_HOST_ACCESS
            | PERM_LOCAL_HASH_TRIAGE
            | PERM_OFFLINE_WASM)
    );
}

#[test]
fn quota_clamping_and_reused_manifest_constants_hold() {
    assert_eq!(MAX_POPUP_BUNDLE_BYTES, MV3_POPUP_MAX_BYTES as u64);
    assert_eq!(
        STRICT_POPUP_BUNDLE_BYTES,
        MV3_POPUP_STRICT_UNCOMPRESSED_BYTES as u64
    );
    assert_eq!(
        EXPECTED_POPUP_LOCALE_COUNT,
        POPUP_REQUIRED_LOCALES.len() as u32
    );
    assert_eq!(
        EXPECTED_POPUP_RTL_LOCALE_COUNT,
        POPUP_RTL_LOCALES.len() as u32
    );

    assert_eq!(clamp_memory_quota_bytes(0), MIN_MEMORY_QUOTA_BYTES);
    assert_eq!(
        clamp_memory_quota_bytes(DEFAULT_MEMORY_QUOTA_BYTES),
        DEFAULT_MEMORY_QUOTA_BYTES
    );
    assert_eq!(clamp_memory_quota_bytes(u64::MAX), MAX_MEMORY_QUOTA_BYTES);

    assert_eq!(clamp_fuel_quota(0), MIN_FUEL_QUOTA);
    assert_eq!(clamp_fuel_quota(DEFAULT_FUEL_QUOTA), DEFAULT_FUEL_QUOTA);
    assert_eq!(clamp_fuel_quota(u64::MAX), MAX_FUEL_QUOTA);

    assert_eq!(
        clamp_popup_budget_bytes(u64::MAX, false),
        MAX_POPUP_BUNDLE_BYTES
    );
    assert_eq!(
        clamp_popup_budget_bytes(u64::MAX, true),
        STRICT_POPUP_BUNDLE_BYTES
    );

    let clamped = clamp_extension_quotas(10, 5, 99_999_999, true);
    assert_eq!(clamped.memory_bytes, MIN_MEMORY_QUOTA_BYTES);
    assert_eq!(clamped.fuel_units, MIN_FUEL_QUOTA);
    assert_eq!(clamped.popup_budget_bytes, STRICT_POPUP_BUNDLE_BYTES);
    assert_eq!(
        clamp_extension_quotas(
            clamped.memory_bytes,
            clamped.fuel_units,
            clamped.popup_budget_bytes,
            true,
        ),
        clamped
    );
}

#[test]
fn api_version_compatibility_and_monotonicity_fail_closed() {
    let v1_2_0 = ExtensionApiVersion::new(1, 2, 0);
    let v1_3_0 = ExtensionApiVersion::current();
    let v1_3_5 = ExtensionApiVersion::new(1, 3, 5);
    let v2_0_0 = ExtensionApiVersion::new(2, 0, 0);

    assert_eq!(v1_3_0.to_string(), "1.3.0");
    assert_eq!(check_api_version_compatibility(v1_3_0, v1_2_0), Ok(v1_3_0));
    assert_eq!(check_api_version_compatibility(v1_3_0, v1_3_0), Ok(v1_3_0));
    assert_eq!(
        check_api_version_compatibility(v1_2_0, v1_3_0),
        Err(ExtensionQuotaError::ApiVersionTooOld {
            host: v1_2_0,
            required_min: v1_3_0,
        })
    );
    assert_eq!(
        check_api_version_compatibility(v2_0_0, v1_3_0),
        Err(ExtensionQuotaError::ApiMajorMismatch {
            host_major: 2,
            extension_major: 1,
        })
    );

    assert_eq!(check_api_version_monotonic(v1_3_0, v1_3_5), Ok(v1_3_5));
    assert_eq!(check_api_version_monotonic(v1_3_0, v2_0_0), Ok(v2_0_0));
    assert_eq!(
        check_api_version_monotonic(v1_3_5, v1_3_0),
        Err(ExtensionQuotaError::ApiVersionRegression {
            previous: v1_3_5,
            next: v1_3_0,
        })
    );
}

#[test]
fn full_manifest_bounds_validation_enforces_mv3_storage_and_popup_caps() {
    let host = ExtensionApiVersion::current();
    let req = ExtensionApiVersion::new(1, 1, 0);

    assert_eq!(
        validate_storage_area(ChromeStorageArea::LocalDisk),
        Err(ExtensionQuotaError::NonSessionStorageAreaForbidden)
    );
    assert_eq!(
        validate_storage_area(ChromeStorageArea::SyncCloud),
        Err(ExtensionQuotaError::NonSessionStorageAreaForbidden)
    );

    let ok = validate_extension_manifest_bounds(
        MV3_MANIFEST_VERSION,
        REQUIRED_SECURITY_PERMISSIONS_MASK | PERM_OPTIONAL_HOST_ACCESS,
        ChromeStorageArea::SessionMemoryOnly,
        host,
        req,
        u64::MAX,
        0,
        16_384,
        true,
    )
    .expect("valid MV3 manifest should pass");
    assert_eq!(ok.manifest_version, 3);
    assert_eq!(ok.quotas.memory_bytes, MAX_MEMORY_QUOTA_BYTES);
    assert_eq!(ok.quotas.fuel_units, MIN_FUEL_QUOTA);
    assert_eq!(ok.quotas.popup_budget_bytes, 16_384);
    assert_eq!(ok.locale_count, 12);
    assert_eq!(ok.rtl_locale_count, 2);

    assert_eq!(
        validate_extension_manifest_bounds(
            2,
            REQUIRED_SECURITY_PERMISSIONS_MASK,
            ChromeStorageArea::SessionMemoryOnly,
            host,
            req,
            DEFAULT_MEMORY_QUOTA_BYTES,
            DEFAULT_FUEL_QUOTA,
            1024,
            true,
        ),
        Err(ExtensionQuotaError::InvalidManifestVersion { version: 2 })
    );

    assert_eq!(
        validate_extension_manifest_bounds(
            MV3_MANIFEST_VERSION,
            REQUIRED_SECURITY_PERMISSIONS_MASK,
            ChromeStorageArea::SessionMemoryOnly,
            host,
            req,
            DEFAULT_MEMORY_QUOTA_BYTES,
            DEFAULT_FUEL_QUOTA,
            STRICT_POPUP_BUNDLE_BYTES + 1,
            true,
        ),
        Err(ExtensionQuotaError::PopupBudgetExceeded {
            actual_bytes: STRICT_POPUP_BUNDLE_BYTES + 1,
            limit_bytes: STRICT_POPUP_BUNDLE_BYTES,
        })
    );
}
