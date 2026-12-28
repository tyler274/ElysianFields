#![forbid(unsafe_code)]
//! Audit QA tests for `ef-asset-baker` SHA-256 format validation, monotonic
//! LOD triangle caps, overflow-safe manifest accounting, and determinism.

use ef_asset_baker::{
    AssetManifestBoundsError, BakedManifestAsset, MAX_LOD_LEVELS, MAX_LOD_TRIS_CEILING,
    MAX_MANIFEST_TOTAL_BYTES, checked_accumulate_bytes_pure, clamp_lod_tris_pure,
    digest_manifest_assets, is_lod_chain_monotonic_pure, validate_lod_tris_chain,
    validate_manifest_entries, validate_sha256_lower_hex,
};

#[test]
fn digest_hex_lod_chain_and_byte_accumulation_fail_closed() {
    let valid_hex = "a".repeat(64);
    let upper_hex = "A".repeat(64);
    assert!(validate_sha256_lower_hex(&valid_hex).is_ok());
    assert!(matches!(
        validate_sha256_lower_hex(&upper_hex),
        Err(AssetManifestBoundsError::InvalidSha256Byte { .. })
    ));
    assert!(matches!(
        validate_sha256_lower_hex("abc"),
        Err(AssetManifestBoundsError::InvalidSha256Length { len: 3 })
    ));

    assert_eq!(clamp_lod_tris_pure(u32::MAX), MAX_LOD_TRIS_CEILING);
    assert!(is_lod_chain_monotonic_pure(1_000, 500));
    assert!(!is_lod_chain_monotonic_pure(500, 1_000));

    assert!(validate_lod_tris_chain(&[1_000, 500, 100]).is_ok());
    assert!(matches!(
        validate_lod_tris_chain(&[]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount { count: 0 })
    ));
    assert!(matches!(
        validate_lod_tris_chain(&[10; MAX_LOD_LEVELS + 1]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount { .. })
    ));
    assert!(matches!(
        validate_lod_tris_chain(&[500, 600]),
        Err(AssetManifestBoundsError::LodNotMonotonic { .. })
    ));

    assert_eq!(
        checked_accumulate_bytes_pure(u64::MAX, 1, MAX_MANIFEST_TOTAL_BYTES),
        Err(AssetManifestBoundsError::ByteTotalOverflow)
    );
    assert!(matches!(
        checked_accumulate_bytes_pure(MAX_MANIFEST_TOTAL_BYTES, 1, u64::MAX),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap { .. })
    ));

    let assets = vec![BakedManifestAsset {
        asset_id: "card-01".to_owned(),
        sha256_hex: valid_hex,
        byte_size: 4_096,
        lod_tris: vec![12_000, 6_000, 1_500],
    }];
    let total = validate_manifest_entries(&assets, MAX_MANIFEST_TOTAL_BYTES).expect("valid");
    assert_eq!(total, 4_096);
    assert_eq!(
        digest_manifest_assets(&assets),
        digest_manifest_assets(&assets)
    );
}
