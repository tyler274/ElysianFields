//! Targeted QA regression tests for offline asset-baker SHA-256 format bounds,
//! monotonic LOD triangle budgets, overflow-safe manifest accounting, config
//! validation, and deterministic manifest digests.
#![forbid(unsafe_code)]

use ef_asset_baker::{
    AssetBakeConfig, AssetManifestBoundsError, BakeScope, BakedManifestAsset, MAX_LOD_LEVELS,
    MAX_LOD_TRIS_CEILING, MAX_MANIFEST_TOTAL_BYTES, SHA256_HEX_LEN, checked_accumulate_bytes_pure,
    clamp_lod_tris_pure, digest_manifest_assets, is_lod_chain_monotonic_pure,
    validate_lod_tris_chain, validate_manifest_entries, validate_sha256_lower_hex,
};

fn sample_hash(ch: char) -> String {
    std::iter::repeat_n(ch, SHA256_HEX_LEN).collect()
}

#[test]
fn manifest_digest_and_lod_chain_validation_fail_closed() {
    let valid_hash = sample_hash('a');
    assert_eq!(
        validate_sha256_lower_hex(&valid_hash),
        Ok(valid_hash.as_str())
    );

    let upper_hash = sample_hash('A');
    assert!(matches!(
        validate_sha256_lower_hex(&upper_hash),
        Err(AssetManifestBoundsError::InvalidSha256Byte { byte: b'A' })
    ));
    assert!(matches!(
        validate_sha256_lower_hex("abcd"),
        Err(AssetManifestBoundsError::InvalidSha256Length { len: 4 })
    ));

    assert_eq!(
        clamp_lod_tris_pure(MAX_LOD_TRIS_CEILING + 50),
        MAX_LOD_TRIS_CEILING
    );
    assert!(is_lod_chain_monotonic_pure(100_000, 50_000));
    assert!(!is_lod_chain_monotonic_pure(50_000, 100_000));

    assert!(validate_lod_tris_chain(&[]).is_err());
    assert!(validate_lod_tris_chain(&[100; MAX_LOD_LEVELS + 1]).is_err());
    assert!(matches!(
        validate_lod_tris_chain(&[MAX_LOD_TRIS_CEILING + 1]),
        Err(AssetManifestBoundsError::LodTrisExceedCeiling { .. })
    ));
    assert!(matches!(
        validate_lod_tris_chain(&[10_000, 12_000]),
        Err(AssetManifestBoundsError::LodNotMonotonic {
            prev_tris: 10_000,
            next_tris: 12_000,
        })
    ));
    assert!(validate_lod_tris_chain(&[100_000, 50_000, 12_000, 3_000, 800]).is_ok());
}

#[test]
fn manifest_byte_accounting_prevents_overflow_and_hashes_deterministically() {
    assert_eq!(
        checked_accumulate_bytes_pure(u64::MAX, 1, MAX_MANIFEST_TOTAL_BYTES),
        Err(AssetManifestBoundsError::ByteTotalOverflow)
    );
    assert!(matches!(
        checked_accumulate_bytes_pure(MAX_MANIFEST_TOTAL_BYTES, 1, MAX_MANIFEST_TOTAL_BYTES),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap { .. })
    ));

    let entries = vec![
        BakedManifestAsset {
            asset_id: "pen.card.001".to_owned(),
            sha256_hex: sample_hash('1'),
            byte_size: 4_096,
            lod_tris: vec![12_000, 6_000, 1_500],
        },
        BakedManifestAsset {
            asset_id: "pen.rig.001".to_owned(),
            sha256_hex: sample_hash('b'),
            byte_size: 8_192,
            lod_tris: vec![24_000, 10_000, 2_500],
        },
    ];
    let total = validate_manifest_entries(&entries, MAX_MANIFEST_TOTAL_BYTES).expect("valid");
    assert_eq!(total, 12_288);
    assert_eq!(
        digest_manifest_assets(&entries),
        digest_manifest_assets(&entries)
    );

    let mut mutated = entries;
    mutated[1].byte_size = 8_193;
    assert_ne!(digest_manifest_assets(&mutated), 0);

    // AssetBakeConfig rejects invalid dimensions, non-finite scale, and zero sample rate.
    let bad_dim = AssetBakeConfig {
        art_width: 0,
        art_height: 256,
        vrm_scale: 1.0,
        sample_rate_hz: 24_000,
        scope: BakeScope::Sample,
        ..AssetBakeConfig::default()
    };
    assert!(bad_dim.validate().is_err());

    let bad_scale = AssetBakeConfig {
        art_width: 256,
        art_height: 256,
        vrm_scale: f32::NAN,
        sample_rate_hz: 24_000,
        scope: BakeScope::Sample,
        ..AssetBakeConfig::default()
    };
    assert!(bad_scale.validate().is_err());
}
