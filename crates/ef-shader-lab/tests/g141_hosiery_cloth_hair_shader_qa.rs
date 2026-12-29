#![forbid(unsafe_code)]

//! G141 QA verifying cloth/hair compute shaders, hosiery uniform ABI alignment,
//! unified ReSTIR reservoir layout, and DLSS 5 neural path-tracing policy guards.

use ef_shader_lab::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, UNIFIED_PATH_RESERVOIR_BYTES,
    is_valid_semantic_class, spatial_halving_policy_valid, style_lock_blend_bps_valid,
    validate_cloth_hair_compute_shaders, verify_hosiery_uniform_layout,
    verify_unified_path_reservoir_layout,
};

#[test]
fn cloth_hair_and_hosiery_shader_layouts_validate_cleanly() {
    let reports =
        validate_cloth_hair_compute_shaders().expect("cloth/hair compute shaders must validate");
    assert!(!reports.is_empty());
    for report in &reports {
        assert!(report.validation_ok, "{}", report.shader_name);
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
        assert_ne!(report.digest, 0);
    }

    let hosiery_bytes = verify_hosiery_uniform_layout().expect("hosiery layout valid");
    assert_eq!(hosiery_bytes, 48);
    assert_eq!(hosiery_bytes % 16, 0);

    let reservoir_bytes = verify_unified_path_reservoir_layout().expect("reservoir layout valid");
    assert_eq!(reservoir_bytes, UNIFIED_PATH_RESERVOIR_BYTES);
    assert_eq!(reservoir_bytes % 16, 0);
}

#[test]
fn dlss5_neural_pt_policy_guards_fail_closed_on_out_of_range_inputs() {
    assert!(style_lock_blend_bps_valid(0));
    assert!(style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS));
    assert!(!style_lock_blend_bps_valid(DLSS5_MAX_STYLE_LOCK_BPS + 1));

    for class_id in 0..DLSS5_SEMANTIC_CLASS_COUNT {
        assert!(is_valid_semantic_class(class_id));
    }
    assert!(!is_valid_semantic_class(DLSS5_SEMANTIC_CLASS_COUNT));

    assert!(spatial_halving_policy_valid(1));
    assert!(!spatial_halving_policy_valid(0));
    assert!(!spatial_halving_policy_valid(2));
}
