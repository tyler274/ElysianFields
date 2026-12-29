#![forbid(unsafe_code)]

use ef_shader_lab::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, clamp_energy_bps,
    is_valid_semantic_class, spatial_halving_policy_valid, style_lock_blend_bps_valid,
    validate_all_shaders, validate_all_wesl_permutations, validate_and_reflect_wgsl,
    validate_dlss5_shaders, verify_hosiery_uniform_layout, verify_unified_path_reservoir_layout,
    verify_wesl_syntax_hygiene,
};

#[test]
fn all_wgsl_and_dlss5_shaders_validate_clean_room() {
    let suite = validate_all_shaders().expect("core WGSL suite must validate");
    assert!(suite.all_valid);
    assert_eq!(suite.hosiery_uniform_bytes, Some(48));
    assert!(suite.hosiery_layout_matches_bridge);
    assert_eq!(verify_hosiery_uniform_layout().expect("hosiery layout"), 48);
    assert_eq!(
        verify_unified_path_reservoir_layout().expect("reservoir layout"),
        64
    );

    let dlss5 = validate_dlss5_shaders().expect("DLSS5 WGSL suite must validate");
    assert!(dlss5.spirv_verified);
    assert!(dlss5.msl_verified);
    assert!(dlss5.wgsl_roundtrip_verified);
    assert_eq!(dlss5.radiance_uniform_bytes, 64);
    assert_eq!(dlss5.ray_recon_uniform_bytes, 64);
}

#[test]
fn all_wesl_permutations_and_hygiene_checks_pass() {
    for id in ef_shader_lab::WeslModuleId::ALL {
        assert!(verify_wesl_syntax_hygiene(id.module_path(), id.source()).is_ok());
    }
    let wesl = validate_all_wesl_permutations().expect("WESL permutations must validate");
    assert!(wesl.all_valid);
    assert!(wesl.permutations_checked > 0);
}

#[test]
fn dlss5_scalar_guards_and_invalid_wgsl_fail_closed() {
    assert_eq!(clamp_energy_bps(u32::MAX), DLSS5_MAX_STYLE_LOCK_BPS);
    assert!(style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS));
    assert!(!style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS + 1));
    assert!(is_valid_semantic_class(DLSS5_SEMANTIC_CLASS_COUNT - 1));
    assert!(!is_valid_semantic_class(DLSS5_SEMANTIC_CLASS_COUNT));
    assert!(!is_valid_semantic_class(u32::MAX));
    assert!(spatial_halving_policy_valid(1));
    assert!(!spatial_halving_policy_valid(0));
    assert!(!spatial_halving_policy_valid(2));

    assert!(validate_and_reflect_wgsl("invalid.wgsl", "fn broken( -> f32 {}").is_err());
    assert!(
        validate_and_reflect_wgsl(
            "ext.wgsl",
            "enable wgpu_ray_query; @compute @workgroup_size(1) fn main() { var rq: ray_query; }",
        )
        .is_err()
    );
}
