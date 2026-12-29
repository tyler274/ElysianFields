//! G144 audit QA suite for `ef-hsr-character-materials` verifying PBR range
//! clamping on contrast layers, garter/denier/stretch bounds, and calibration
//! variant validation.

#![forbid(unsafe_code)]

use ef_hsr_character_materials::{
    BenchmarkCharacterId, HsrMaterialError, MAX_BPS, MAX_DENIER, MAX_IOR_MILLI,
    MAX_SKINDENTATION_UM, MIN_DENIER, MIN_IOR_MILLI, all_presets, all_reference_garment_presets,
    calibration_variants, clamp_denier, clamp_ior_milli, clamp_skindentation_um,
    evaluate_denier_opacity_bps, preset_for,
};

#[test]
fn all_presets_variants_and_reference_garments_pass_range_validation() {
    for preset in all_presets() {
        preset
            .validate()
            .expect("canonical preset must satisfy range validation");
    }
    for variant in calibration_variants() {
        variant
            .validate()
            .expect("calibration variant must satisfy range validation");
    }
    for ref_preset in all_reference_garment_presets() {
        ref_preset
            .validate()
            .expect("reference garment preset must validate");
        let low = evaluate_denier_opacity_bps(&ref_preset.denier_falloff, 0);
        let high = evaluate_denier_opacity_bps(&ref_preset.denier_falloff, u16::MAX);
        assert!(low <= MAX_BPS);
        assert!(high <= MAX_BPS);
    }
}

#[test]
fn contrast_layers_and_physical_ranges_fail_closed() {
    let mut bad_rough = preset_for(BenchmarkCharacterId::Kafka);
    bad_rough.contrast_layers[0].roughness = 1.25;
    assert!(matches!(
        bad_rough.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_metal = preset_for(BenchmarkCharacterId::Kafka);
    bad_metal.contrast_layers[0].metallic = -0.1;
    assert!(matches!(
        bad_metal.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_albedo = preset_for(BenchmarkCharacterId::Kafka);
    bad_albedo.contrast_layers[0].base_color_linear[0] = 1.5;
    assert!(matches!(
        bad_albedo.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_sheen = preset_for(BenchmarkCharacterId::Kafka);
    bad_sheen.contrast_layers[0].sheen_weight = -0.01;
    assert!(matches!(
        bad_sheen.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_denier = preset_for(BenchmarkCharacterId::Kafka);
    bad_denier.denier_range = Some([40.0, 20.0]);
    assert!(matches!(
        bad_denier.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_stretch = preset_for(BenchmarkCharacterId::Kafka);
    bad_stretch.compression_bunching_stretch = Some(0.0);
    assert!(matches!(
        bad_stretch.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_garter_axial = preset_for(BenchmarkCharacterId::Kafka);
    bad_garter_axial.garter_rigs[0].axial_t = 1.2;
    assert!(matches!(
        bad_garter_axial.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_garter_radius = preset_for(BenchmarkCharacterId::Kafka);
    bad_garter_radius.garter_rigs[0].thigh_radius_m = 0.0;
    assert!(matches!(
        bad_garter_radius.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));
}

#[test]
fn calibration_variant_and_integer_clamps_fail_closed() {
    let mut bad_variant = calibration_variants()
        .into_iter()
        .next()
        .expect("at least one variant");
    bad_variant.denier_target = f32::NAN;
    assert!(matches!(
        bad_variant.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let mut bad_variant_layer = calibration_variants()
        .into_iter()
        .next()
        .expect("at least one variant");
    bad_variant_layer.contrast_layers[0].roughness = 2.0;
    assert!(matches!(
        bad_variant_layer.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    assert_eq!(clamp_denier(0), MIN_DENIER);
    assert_eq!(clamp_denier(u16::MAX), MAX_DENIER);
    assert_eq!(clamp_ior_milli(0), MIN_IOR_MILLI);
    assert_eq!(clamp_ior_milli(u16::MAX), MAX_IOR_MILLI);
    assert_eq!(clamp_skindentation_um(u16::MAX), MAX_SKINDENTATION_UM);
}
