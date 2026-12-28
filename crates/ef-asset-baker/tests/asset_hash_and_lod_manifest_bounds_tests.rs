use ef_asset_baker::{
    AssetManifestBoundsError, BakedManifestAsset, MAX_LOD_TRIS_CEILING, MAX_MANIFEST_TOTAL_BYTES,
    SHA256_HEX_LEN, checked_accumulate_bytes_pure, digest_manifest_assets, validate_lod_tris_chain,
    validate_manifest_entries, validate_sha256_lower_hex,
};

#[test]
fn digest_lower_hex_and_lod_chain_validate_fail_closed() {
    let valid = "a".repeat(SHA256_HEX_LEN);
    assert_eq!(validate_sha256_lower_hex(&valid), Ok(valid.as_str()));

    let upper = "A".repeat(SHA256_HEX_LEN);
    assert_eq!(
        validate_sha256_lower_hex(&upper),
        Err(AssetManifestBoundsError::InvalidSha256Byte { byte: b'A' })
    );
    assert_eq!(
        validate_sha256_lower_hex("abc"),
        Err(AssetManifestBoundsError::InvalidSha256Length { len: 3 })
    );
    let mut bad = valid.clone();
    bad.replace_range(0..1, "g");
    assert_eq!(
        validate_sha256_lower_hex(&bad),
        Err(AssetManifestBoundsError::InvalidSha256Byte { byte: b'g' })
    );

    assert_eq!(validate_lod_tris_chain(&[120_000, 60_000, 15_000]), Ok(()));
    assert_eq!(
        validate_lod_tris_chain(&[]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount { count: 0 })
    );
    assert_eq!(
        validate_lod_tris_chain(&[MAX_LOD_TRIS_CEILING + 1]),
        Err(AssetManifestBoundsError::LodTrisExceedCeiling {
            tris: MAX_LOD_TRIS_CEILING + 1,
        })
    );
    assert_eq!(
        validate_lod_tris_chain(&[10_000, 12_000]),
        Err(AssetManifestBoundsError::LodNotMonotonic {
            prev_tris: 10_000,
            next_tris: 12_000,
        })
    );
}

#[test]
fn manifest_byte_accounting_is_overflow_safe_and_deterministic() {
    assert_eq!(
        checked_accumulate_bytes_pure(u64::MAX, 1, u64::MAX),
        Err(AssetManifestBoundsError::ByteTotalOverflow)
    );
    assert_eq!(
        checked_accumulate_bytes_pure(MAX_MANIFEST_TOTAL_BYTES, 1, u64::MAX),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: MAX_MANIFEST_TOTAL_BYTES + 1,
            cap: MAX_MANIFEST_TOTAL_BYTES,
        })
    );

    let entries = vec![
        BakedManifestAsset {
            asset_id: "rig_stelle".to_owned(),
            sha256_hex: "0123456789abcdef".repeat(4),
            byte_size: 4_096,
            lod_tris: vec![64_000, 32_000, 8_000],
        },
        BakedManifestAsset {
            asset_id: "rig_kafka".to_owned(),
            sha256_hex: "fedcba9876543210".repeat(4),
            byte_size: 2_048,
            lod_tris: vec![50_000, 20_000, 5_000],
        },
    ];
    assert_eq!(validate_manifest_entries(&entries, 10_000), Ok(6_144));
    assert_eq!(
        validate_manifest_entries(&entries, 5_000),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: 6_144,
            cap: 5_000,
        })
    );
    assert_ne!(digest_manifest_assets(&entries), 0);
}
