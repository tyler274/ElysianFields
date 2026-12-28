//! G143 QA tests for `ef-gpu-holo-summon-render` pass budgets, layer caps,
//! opacity blending, non-finite uniform rejection, and CPU fallback determinism.

#![forbid(unsafe_code)]

use ef_gpu_holo_summon_render::{
    GpuInitMode, HOLO_SUMMON_UNIFORM_BYTES, HoloSummonUniforms, MAX_FOIL_BLOOM_LAYERS,
    MAX_HOLO_DIMENSION, MAX_HOLO_FRAME_BUDGET_US, MIN_FOIL_BLOOM_LAYERS, MIN_HOLO_FRAME_BUDGET_US,
    OPACITY_BPS_SCALE, allocate_holo_pass_budget_pure, blend_opacity_bps_pure,
    clamp_foil_bloom_layers_pure, clamp_holo_frame_budget_us_pure, clamp_opacity_bps_pure,
    push_foil_bloom_layers_pure, run_gpu_holo_summon_showcase_with_mode, validate_capture_dims,
    validate_scene11_shader, workgroup_dispatch_2d,
};

#[test]
fn holo_pass_budget_layer_caps_and_opacity_blending_hold() {
    assert_eq!(clamp_holo_frame_budget_us_pure(0), MIN_HOLO_FRAME_BUDGET_US);
    assert_eq!(
        clamp_holo_frame_budget_us_pure(u32::MAX),
        MAX_HOLO_FRAME_BUDGET_US
    );

    let alloc = allocate_holo_pass_budget_pure(3_000, 4_000, 2_500);
    assert_eq!(alloc.granted_us, 1_000);
    assert_eq!(alloc.deferred_us, 1_500);
    assert_eq!(alloc.allocated_after_us, 4_000);

    assert_eq!(clamp_foil_bloom_layers_pure(0), MIN_FOIL_BLOOM_LAYERS);
    assert_eq!(
        clamp_foil_bloom_layers_pure(u16::MAX),
        MAX_FOIL_BLOOM_LAYERS
    );
    let layers = push_foil_bloom_layers_pure(14, MAX_FOIL_BLOOM_LAYERS, 5);
    assert_eq!(layers.granted, 2);
    assert_eq!(layers.rejected, 3);
    assert_eq!(layers.active_after, MAX_FOIL_BLOOM_LAYERS);

    assert_eq!(clamp_opacity_bps_pure(u16::MAX), OPACITY_BPS_SCALE);
    assert_eq!(blend_opacity_bps_pure(0, 4_000), 4_000);
    assert_eq!(
        blend_opacity_bps_pure(OPACITY_BPS_SCALE, 0),
        OPACITY_BPS_SCALE
    );
    assert!(blend_opacity_bps_pure(5_000, 5_000) <= OPACITY_BPS_SCALE);
}

#[test]
fn uniforms_capture_dims_and_shader_reject_invalid_inputs() {
    assert!(validate_capture_dims(0, 32).is_err());
    assert!(validate_capture_dims(MAX_HOLO_DIMENSION + 1, 32).is_err());
    assert_eq!(workgroup_dispatch_2d(9, 17), (2, 3, 1));

    let valid = HoloSummonUniforms::canonical(64, 64);
    assert!(valid.validate().is_ok());
    assert_eq!(valid.to_le_bytes().len(), HOLO_SUMMON_UNIFORM_BYTES);

    let mut bad = valid;
    bad.foil_intensity = f32::NAN;
    assert!(bad.validate().is_err());

    let mut bad_time = valid;
    bad_time.holo_intensity = f32::INFINITY;
    assert!(bad_time.validate().is_err());

    let report = validate_scene11_shader().expect("scene11 shader validates");
    assert!(report.wgsl_out_bytes > 0);
}

#[test]
fn holo_summon_cpu_fallback_showcase_is_deterministic_and_zero_leak() {
    let a = run_gpu_holo_summon_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    let b = run_gpu_holo_summon_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    assert!(a.all_passed);
    assert_eq!(a.report_digest, b.report_digest);
    assert_eq!(a.total_nan_pixels, 0);
    assert_eq!(a.total_leaked_bytes, 0);
    assert!(a.adapter.skipped_no_adapter);
}
