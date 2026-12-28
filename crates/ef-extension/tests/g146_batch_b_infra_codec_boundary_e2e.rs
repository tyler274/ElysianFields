//! G146 Batch B E2E coverage for `ef-extension`: manifest/quota clamping,
//! security permissions, and deterministic SHA-256 receipts.

#![forbid(unsafe_code)]

use ef_extension::{
    ChromeStorageArea, MAX_FUEL_QUOTA, MAX_MEMORY_QUOTA_BYTES, MIN_FUEL_QUOTA,
    MIN_MEMORY_QUOTA_BYTES, clamp_fuel_quota, clamp_memory_quota_bytes, sha256_hex,
    validate_storage_area,
};

#[test]
fn extension_quotas_storage_area_and_sha256_hold() {
    assert_eq!(clamp_fuel_quota(0), MIN_FUEL_QUOTA);
    assert_eq!(clamp_fuel_quota(u64::MAX), MAX_FUEL_QUOTA);
    assert_eq!(clamp_memory_quota_bytes(0), MIN_MEMORY_QUOTA_BYTES);
    assert_eq!(clamp_memory_quota_bytes(u64::MAX), MAX_MEMORY_QUOTA_BYTES);
    assert!(validate_storage_area(ChromeStorageArea::SessionMemoryOnly).is_ok());
    assert!(validate_storage_area(ChromeStorageArea::LocalDisk).is_err());
    assert!(validate_storage_area(ChromeStorageArea::SyncCloud).is_err());
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
