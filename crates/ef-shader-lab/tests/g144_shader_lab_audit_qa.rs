//! G144.69 QA audit suite for `ef-shader-lab`:
//! - DLSS 5 uniform alignment, semantic class IDs, style-lock BPS, and halving ban checks
//! - Non-finite radiance uniform rejection
//! - Full embedded shader catalog validation pass

#![forbid(unsafe_code)]

use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, DLSS5_UNIFORM_BYTES,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms, clamp_energy_bps, is_valid_semantic_class,
    spatial_halving_policy_valid, style_lock_blend_bps_valid, validate_dlss5_radiance_uniforms,
    verify_uniform_16_byte_alignment,
};
use ef_shader_lab::validate_all_shaders;

#[test]
fn dlss5_uniform_and_policy_guards_fail_closed() {
    assert!(verify_uniform_16_byte_alignment(DLSS5_UNIFORM_BYTES as u32));
    assert!(!verify_uniform_16_byte_alignment(0));
    assert!(!verify_uniform_16_byte_alignment(18));

    assert!(is_valid_semantic_class(DLSS5_SEMANTIC_CLASS_COUNT - 1));
    assert!(!is_valid_semantic_class(DLSS5_SEMANTIC_CLASS_COUNT));

    assert!(style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS));
    assert!(!style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS + 1));
    assert_eq!(clamp_energy_bps(u32::MAX), DLSS5_MAX_STYLE_LOCK_BPS);

    assert!(spatial_halving_policy_valid(1));
    assert!(!spatial_halving_policy_valid(0));

    let rad = Dlss5NeuralRadianceUniforms::default();
    assert!(validate_dlss5_radiance_uniforms(&rad).is_ok());
    let mut bad_rad = rad;
    bad_rad.max_radiance_clamp = f32::NAN;
    assert!(validate_dlss5_radiance_uniforms(&bad_rad).is_err());

    let recon = Dlss5RayReconUniforms::default();
    assert_eq!(recon.forbid_spatial_radius_halving, 1);
}

#[test]
fn shader_lab_catalog_validates_cleanly() {
    let report = validate_all_shaders().expect("all shaders validate");
    assert!(report.total_shaders > 0);
}
