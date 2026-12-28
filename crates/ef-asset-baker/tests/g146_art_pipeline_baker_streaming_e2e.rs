//! G146.44 E2E QA suite for `ef-asset-baker`:
//! - Asset bake config bounds (zero/oversize dimensions, non-finite VRM scale, sample rate)
//! - Deterministic manifest hashing, monotonic LOD chain, and overflow-safe byte caps

#![forbid(unsafe_code)]

use ef_asset_baker::{
    AssetBakeConfig, AssetManifestBoundsError, BakedManifestAsset, MAX_LOD_TRIS_CEILING,
    MAX_MANIFEST_TOTAL_BYTES, checked_accumulate_bytes_pure, clamp_lod_tris_pure,
    digest_manifest_assets, validate_manifest_entries,
};

#[test]
fn baker_config_and_manifest_accounting_fail_closed() {
    let mut cfg = AssetBakeConfig::default();
    assert!(cfg.validate().is_ok());

    cfg.art_width = 0;
    assert!(cfg.validate().is_err());
    cfg.art_width = AssetBakeConfig::default().art_width;

    for bad_scale in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, 1.0e25] {
        cfg.vrm_scale = bad_scale;
        assert!(cfg.validate().is_err(), "must reject vrm_scale={bad_scale}");
    }
    cfg.vrm_scale = AssetBakeConfig::default().vrm_scale;
    cfg.sample_rate_hz = u32::MAX;
    assert!(cfg.validate().is_err());

    assert_eq!(clamp_lod_tris_pure(u32::MAX), MAX_LOD_TRIS_CEILING);
    assert_eq!(
        checked_accumulate_bytes_pure(u64::MAX, 16, MAX_MANIFEST_TOTAL_BYTES),
        Err(AssetManifestBoundsError::ByteTotalOverflow)
    );

    let sha = "b".repeat(64);
    let assets = vec![BakedManifestAsset {
        asset_id: "card-01".to_owned(),
        sha256_hex: sha,
        byte_size: 2_048,
        lod_tris: vec![10_000, 5_000, 1_200],
    }];
    assert_eq!(
        validate_manifest_entries(&assets, MAX_MANIFEST_TOTAL_BYTES).expect("valid"),
        2_048
    );
    assert_eq!(
        digest_manifest_assets(&assets),
        digest_manifest_assets(&assets)
    );
}
