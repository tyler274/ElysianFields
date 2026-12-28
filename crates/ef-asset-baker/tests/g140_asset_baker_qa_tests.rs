#![forbid(unsafe_code)]

//! Integration QA covering deterministic asset baking, config validation,
//! lowercase SHA-256 manifest formatting, monotonic LOD triangle chains,
//! overflow-safe manifest byte accounting, and deterministic manifest digests.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_asset_baker::{
    AssetBakeConfig, AssetBakerError, AssetManifestBoundsError, BakeScope, BakedManifestAsset,
    MAX_LOD_LEVELS, MAX_LOD_TRIS_CEILING, MAX_MANIFEST_TOTAL_BYTES, SHA256_HEX_LEN,
    bake_layered_key_art, bake_set_production_assets, checked_accumulate_bytes_pure,
    clamp_lod_tris_pure, digest_manifest_assets, is_lod_chain_monotonic_pure,
    records_to_asset_inputs, validate_lod_tris_chain, validate_manifest_entries,
    validate_sha256_lower_hex,
};
use ef_hsr_sets::{PlanarSetId, xianzhou_luofu_set};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct ScopedBakeDir {
    path: PathBuf,
}

impl ScopedBakeDir {
    fn new(tag: &str) -> Self {
        let idx = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef_g140_asset_baker_{tag}_{pid}_{idx}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create scoped bake dir");
        Self { path }
    }
}

impl Drop for ScopedBakeDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn config_validation_and_deterministic_layered_bake_hold() {
    let mut bad_dims = AssetBakeConfig {
        art_width: 0,
        ..AssetBakeConfig::default()
    };
    assert!(matches!(
        bad_dims.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
    bad_dims.art_width = 64;
    bad_dims.vrm_scale = f32::NAN;
    assert!(matches!(
        bad_dims.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
    bad_dims.vrm_scale = 1.5;
    bad_dims.sample_rate_hz = 0;
    assert!(matches!(
        bad_dims.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    let inputs = records_to_asset_inputs(&xianzhou_luofu_set());
    let b1 = bake_layered_key_art(&inputs[0], 64, 90).expect("bake 1");
    let b2 = bake_layered_key_art(&inputs[0], 64, 90).expect("bake 2");
    assert_eq!(b1, b2);
}

#[test]
fn manifest_sha256_lod_chain_and_byte_budget_bounds_fail_closed() {
    let valid_sha = "a".repeat(SHA256_HEX_LEN);
    assert_eq!(
        validate_sha256_lower_hex(&valid_sha),
        Ok(valid_sha.as_str())
    );
    assert_eq!(
        validate_sha256_lower_hex("abc"),
        Err(AssetManifestBoundsError::InvalidSha256Length { len: 3 })
    );
    let upper_sha = "A".repeat(SHA256_HEX_LEN);
    assert_eq!(
        validate_sha256_lower_hex(&upper_sha),
        Err(AssetManifestBoundsError::InvalidSha256Byte { byte: b'A' })
    );

    assert_eq!(clamp_lod_tris_pure(u32::MAX), MAX_LOD_TRIS_CEILING);
    assert!(is_lod_chain_monotonic_pure(10_000, 5_000));
    assert!(!is_lod_chain_monotonic_pure(5_000, 10_000));
    assert_eq!(
        validate_lod_tris_chain(&[]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount { count: 0 })
    );
    assert_eq!(
        validate_lod_tris_chain(&[100; MAX_LOD_LEVELS + 1]),
        Err(AssetManifestBoundsError::InvalidLodLevelCount {
            count: MAX_LOD_LEVELS + 1,
        })
    );
    assert_eq!(
        validate_lod_tris_chain(&[MAX_LOD_TRIS_CEILING + 1]),
        Err(AssetManifestBoundsError::LodTrisExceedCeiling {
            tris: MAX_LOD_TRIS_CEILING + 1,
        })
    );
    assert_eq!(
        validate_lod_tris_chain(&[500, 600]),
        Err(AssetManifestBoundsError::LodNotMonotonic {
            prev_tris: 500,
            next_tris: 600,
        })
    );

    assert_eq!(
        checked_accumulate_bytes_pure(u64::MAX, 1, MAX_MANIFEST_TOTAL_BYTES),
        Err(AssetManifestBoundsError::ByteTotalOverflow)
    );
    assert_eq!(
        checked_accumulate_bytes_pure(900, 200, 1_000),
        Err(AssetManifestBoundsError::ByteTotalExceedsCap {
            attempted: 1_100,
            cap: 1_000,
        })
    );

    let entries = vec![
        BakedManifestAsset {
            asset_id: "card_01".to_owned(),
            sha256_hex: valid_sha.clone(),
            byte_size: 1_024,
            lod_tris: vec![10_000, 5_000, 2_500],
        },
        BakedManifestAsset {
            asset_id: "card_02".to_owned(),
            sha256_hex: "b".repeat(SHA256_HEX_LEN),
            byte_size: 2_048,
            lod_tris: vec![8_000, 4_000],
        },
    ];
    assert_eq!(validate_manifest_entries(&entries, 4_096), Ok(3_072));
    assert_eq!(
        digest_manifest_assets(&entries),
        digest_manifest_assets(&entries)
    );
    assert_ne!(digest_manifest_assets(&entries), 0);
}

#[test]
fn set_production_bake_report_is_byte_deterministic() {
    let d1 = ScopedBakeDir::new("run1");
    let d2 = ScopedBakeDir::new("run2");
    let cfg = AssetBakeConfig {
        art_width: 64,
        art_height: 90,
        vrm_scale: 1.65,
        sample_rate_hz: 24_000,
        scope: BakeScope::Sample,
        ..AssetBakeConfig::default()
    };
    let r1 =
        bake_set_production_assets(PlanarSetId::XianzhouLuofu, &d1.path, &cfg).expect("bake r1");
    let r2 =
        bake_set_production_assets(PlanarSetId::XianzhouLuofu, &d2.path, &cfg).expect("bake r2");
    assert!(r1.passed);
    assert_eq!(r1.bake_hash, r2.bake_hash);
    assert_eq!(r1.total_bytes, r2.total_bytes);
    assert_eq!(r1.cards_baked, r2.cards_baked);
}
