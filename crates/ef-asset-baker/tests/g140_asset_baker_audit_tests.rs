//! Focused audit and regression tests for `ef-asset-baker`.

#![forbid(unsafe_code)]

use std::path::Path;

use ef_asset_baker::{
    AssetBakeConfig, AssetBakerError, MAX_MANIFEST_TOTAL_BYTES, bake_19bone_vrm_summon_glb,
    bake_layered_key_art, bake_voicebox_pack, checked_accumulate_bytes_pure,
    records_to_asset_inputs, validate_sha256_lower_hex,
};
use ef_asset_pipeline::DistributionProfile;
use ef_hsr_sets::{PlanarSetId, records_for_planar_set};

#[test]
fn config_and_bakers_reject_oversized_and_non_finite_parameters() {
    let sample =
        records_to_asset_inputs(&records_for_planar_set(PlanarSetId::PenaconySet1))[0].clone();

    assert!(matches!(
        bake_layered_key_art(&sample, 4_097, 64),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
    assert!(matches!(
        bake_layered_key_art(&sample, 0, 64),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    assert!(matches!(
        bake_19bone_vrm_summon_glb(&sample, f32::MAX),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
    assert!(matches!(
        bake_19bone_vrm_summon_glb(&sample, f32::NAN),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
    assert!(matches!(
        bake_19bone_vrm_summon_glb(&sample, 0.0),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    assert!(matches!(
        bake_voicebox_pack(
            "PEN",
            &[sample],
            Path::new("unused_out"),
            u32::MAX,
            DistributionProfile::NonCommercial,
        ),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    let bad_cfg = AssetBakeConfig {
        art_width: 10_000,
        ..AssetBakeConfig::default()
    };
    assert!(matches!(
        bad_cfg.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    let bad_rate = AssetBakeConfig {
        sample_rate_hz: 192_001,
        ..AssetBakeConfig::default()
    };
    assert!(matches!(
        bad_rate.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));

    let bad_scale = AssetBakeConfig {
        vrm_scale: f32::INFINITY,
        ..AssetBakeConfig::default()
    };
    assert!(matches!(
        bad_scale.validate(),
        Err(AssetBakerError::InvalidConfig { .. })
    ));
}

#[test]
fn manifest_hex_and_byte_accumulation_fail_closed() {
    assert!(validate_sha256_lower_hex(&"a".repeat(64)).is_ok());
    assert!(validate_sha256_lower_hex(&"A".repeat(64)).is_err());
    assert!(validate_sha256_lower_hex("short").is_err());
    assert!(checked_accumulate_bytes_pure(u64::MAX, 1, MAX_MANIFEST_TOTAL_BYTES).is_err());
    assert!(
        checked_accumulate_bytes_pure(MAX_MANIFEST_TOTAL_BYTES, 1, MAX_MANIFEST_TOTAL_BYTES)
            .is_err()
    );
}
