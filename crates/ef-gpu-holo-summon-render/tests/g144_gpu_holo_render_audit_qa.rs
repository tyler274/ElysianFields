//! G144 audit QA suite for `ef-gpu-holo-summon-render` checking capture
//! dimension overflow guards, CPU-reference parity determinism, and budget caps.

#![forbid(unsafe_code)]

use ef_gpu_holo_summon_render::{
    GpuInitMode, HoloSummonRenderError, HoloSummonUniforms, MAX_FOIL_BLOOM_LAYERS,
    MAX_HOLO_DIMENSION, OPACITY_BPS_SCALE, allocate_holo_pass_budget_pure, blend_opacity_bps_pure,
    init_gpu_context, push_foil_bloom_layers_pure, render_scene11_cpu_reference,
    run_scene11_holo_summon, validate_capture_dims, validate_scene11_shader, workgroup_dispatch_2d,
};

#[test]
fn capture_dims_and_render_cpu_reference_reject_invalid_sizes() {
    for (w, h) in [
        (0, 16),
        (16, 0),
        (MAX_HOLO_DIMENSION + 1, 16),
        (16, MAX_HOLO_DIMENSION + 1),
        (u32::MAX, u32::MAX),
    ] {
        assert!(matches!(
            validate_capture_dims(w, h),
            Err(HoloSummonRenderError::InvalidDimensions { .. })
        ));
        let u = HoloSummonUniforms::canonical(w, h);
        assert!(matches!(
            render_scene11_cpu_reference(&u),
            Err(HoloSummonRenderError::InvalidDimensions { .. })
        ));
    }
    assert_eq!(
        validate_capture_dims(MAX_HOLO_DIMENSION, MAX_HOLO_DIMENSION).expect("max dims valid"),
        (MAX_HOLO_DIMENSION as usize) * (MAX_HOLO_DIMENSION as usize)
    );
    assert_eq!(workgroup_dispatch_2d(1, 9), (1, 2, 1));
    assert_eq!(
        workgroup_dispatch_2d(MAX_HOLO_DIMENSION, MAX_HOLO_DIMENSION),
        (MAX_HOLO_DIMENSION / 8, MAX_HOLO_DIMENSION / 8, 1)
    );
}

#[test]
fn scene11_fallback_run_is_deterministic_finite_and_zero_leak() {
    let ctx = init_gpu_context(GpuInitMode::ForceCpuFallback);
    assert!(ctx.summary().skipped_no_adapter);

    let shader_report = validate_scene11_shader().expect("wgsl shader validates");
    assert!(shader_report.wgsl_out_bytes > 0);

    let uniforms = HoloSummonUniforms::canonical(32, 32);
    let (res_a, frame_a) =
        run_scene11_holo_summon(&ctx, &uniforms).expect("fallback render succeeds");
    let (res_b, frame_b) =
        run_scene11_holo_summon(&ctx, &uniforms).expect("repeat fallback render succeeds");

    assert!(res_a.passed);
    assert_eq!(res_a.digest, res_b.digest);
    assert_eq!(frame_a.pixels, frame_b.pixels);
    assert_eq!(res_a.nan_pixel_count, 0);
    assert_eq!(res_a.leaked_bytes, 0);
    assert!(res_a.mean_hdr_luminance.is_finite());
}

#[test]
fn uniform_bounds_and_integer_budget_saturation_hold() {
    let mut bad_steps = HoloSummonUniforms::canonical(16, 16);
    bad_steps.march_steps = 3;
    assert!(matches!(
        bad_steps.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "march_steps",
            ..
        })
    ));
    bad_steps.march_steps = 49;
    assert!(matches!(
        bad_steps.validate(),
        Err(HoloSummonRenderError::InvalidUniform {
            name: "march_steps",
            ..
        })
    ));

    let mut bad_denier = HoloSummonUniforms::canonical(16, 16);
    bad_denier.denier_sheer = 4.99;
    assert!(bad_denier.validate().is_err());

    let mut bad_cutoff = HoloSummonUniforms::canonical(16, 16);
    bad_cutoff.alpha_cutoff = 0.96;
    assert!(bad_cutoff.validate().is_err());

    let mut bad_exp = HoloSummonUniforms::canonical(16, 16);
    bad_exp.exposure = 0.0;
    assert!(bad_exp.validate().is_err());

    let alloc = allocate_holo_pass_budget_pure(u32::MAX, 100, u32::MAX);
    assert_eq!(alloc.granted_us, 0);
    assert_eq!(alloc.deferred_us, u32::MAX);

    let push = push_foil_bloom_layers_pure(u16::MAX, MAX_FOIL_BLOOM_LAYERS, u16::MAX);
    assert_eq!(push.granted, 0);
    assert_eq!(push.active_after, MAX_FOIL_BLOOM_LAYERS);

    assert!(blend_opacity_bps_pure(u16::MAX, u16::MAX) <= OPACITY_BPS_SCALE);
}
