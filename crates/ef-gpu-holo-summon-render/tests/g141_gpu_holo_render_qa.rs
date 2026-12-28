//! G141.79 QA integration tests for `ef-gpu-holo-summon-render`.
//!
//! Covers holographic pass budget and foil/bloom layer stack conservation,
//! opacity basis-point composition, uniform non-finite/range validation,
//! WGSL shader reflection validation, and deterministic `glam`-backed Scene 11
//! CPU reference output.

#![forbid(unsafe_code)]

use ef_gpu_holo_summon_render::{
    HOLO_SUMMON_UNIFORM_BYTES, HoloSummonRenderError, HoloSummonUniforms, MAX_FOIL_BLOOM_LAYERS,
    MAX_HOLO_FRAME_BUDGET_US, MIN_FOIL_BLOOM_LAYERS, MIN_HOLO_FRAME_BUDGET_US, OPACITY_BPS_SCALE,
    allocate_holo_pass_budget_pure, blend_opacity_bps_pure, clamp_foil_bloom_layers_pure,
    clamp_holo_frame_budget_us_pure, clamp_opacity_bps_pure, push_foil_bloom_layers_pure,
    render_scene11_cpu_reference, validate_scene11_shader,
};

#[test]
fn holo_pass_budget_layer_stack_and_opacity_bounds_conserve_exact_totals() {
    assert_eq!(clamp_holo_frame_budget_us_pure(0), MIN_HOLO_FRAME_BUDGET_US);
    assert_eq!(
        clamp_holo_frame_budget_us_pure(u32::MAX),
        MAX_HOLO_FRAME_BUDGET_US
    );

    let pass = allocate_holo_pass_budget_pure(3_500, 4_000, 1_200);
    assert_eq!(pass.granted_us, 500);
    assert_eq!(pass.deferred_us, 700);
    assert_eq!(pass.granted_us + pass.deferred_us, 1_200);
    assert_eq!(pass.allocated_after_us, pass.frame_budget_us);

    assert_eq!(clamp_foil_bloom_layers_pure(0), MIN_FOIL_BLOOM_LAYERS);
    assert_eq!(
        clamp_foil_bloom_layers_pure(u16::MAX),
        MAX_FOIL_BLOOM_LAYERS
    );

    let stack = push_foil_bloom_layers_pure(14, 500, 10);
    assert_eq!(stack.cap, MAX_FOIL_BLOOM_LAYERS);
    assert_eq!(stack.granted, 2);
    assert_eq!(stack.rejected, 8);
    assert_eq!(stack.granted + stack.rejected, 10);
    assert_eq!(stack.active_after, MAX_FOIL_BLOOM_LAYERS);

    assert_eq!(clamp_opacity_bps_pure(u16::MAX), OPACITY_BPS_SCALE);
    assert_eq!(
        blend_opacity_bps_pure(OPACITY_BPS_SCALE, 5_000),
        OPACITY_BPS_SCALE
    );
    assert_eq!(blend_opacity_bps_pure(0, 4_321), 4_321);
    assert_eq!(blend_opacity_bps_pure(5_000, 5_000), 7_500);
}

#[test]
fn scene11_uniforms_reject_non_finite_and_out_of_range_and_shader_validates() {
    let report = validate_scene11_shader().expect("scene11 WGSL must validate");
    assert!(!report.entry_points.is_empty());
    assert_eq!(HOLO_SUMMON_UNIFORM_BYTES, 64);

    let u = HoloSummonUniforms::canonical(16, 16);
    u.validate().expect("canonical scene11 valid");

    let mut bad_steps = u;
    bad_steps.march_steps = 3;
    assert!(matches!(
        bad_steps.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "march_steps",
            ..
        })
    ));

    let mut nan_holo = u;
    nan_holo.holo_intensity = f32::NAN;
    assert!(matches!(
        nan_holo.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "holo_intensity",
            ..
        })
    ));

    let mut inf_exp = u;
    inf_exp.exposure = f32::INFINITY;
    assert!(matches!(
        inf_exp.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "exposure",
            ..
        })
    ));
}

#[test]
fn scene11_cpu_reference_is_deterministic_and_strictly_finite() {
    let u = HoloSummonUniforms::canonical(16, 16);
    let out_a = render_scene11_cpu_reference(&u).expect("scene11 ref a");
    let out_b = render_scene11_cpu_reference(&u).expect("scene11 ref b");
    assert_eq!(out_a, out_b);
    assert_eq!(out_a.1.len(), 16 * 16);
    assert!(out_a.1.iter().all(|px| px.iter().all(|c| c.is_finite())));
}
