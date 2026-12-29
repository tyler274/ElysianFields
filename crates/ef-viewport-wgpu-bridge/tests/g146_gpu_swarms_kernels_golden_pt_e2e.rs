#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-viewport-wgpu-bridge`:
//! WebGPU surface resize clamping, `u32::MAX` pixel-count overflow guards,
//! frame-pacing FPS / budget monotonicity, hosiery uniform validation on
//! extreme/negative coverage, and pass-descriptor validation.

use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget, plan_viewport_render_graph};
use ef_viewport_wgpu_bridge::{
    HOSIERY_UNIFORM_BLOCK_SIZE, MAX_SURFACE_DIM, MAX_TARGET_FPS, MIN_SURFACE_DIM, MIN_TARGET_FPS,
    SurfacePacingBoundsError, build_hosiery_uniform_block, checked_surface_pixel_count_pure,
    clamp_surface_size_pure, clamp_target_fps_pure, compile_pass_descriptors,
    frame_budget_us_for_fps_pure, is_frame_within_pacing_budget_pure, validate_surface_size_pure,
};

#[test]
fn surface_resize_and_frame_pacing_clamp_safely() {
    assert_eq!(
        clamp_surface_size_pure(0, u32::MAX),
        (MIN_SURFACE_DIM, MAX_SURFACE_DIM)
    );
    assert!(matches!(
        validate_surface_size_pure(0, 720),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' })
    ));
    assert!(matches!(
        validate_surface_size_pure(1280, MAX_SURFACE_DIM + 1),
        Err(SurfacePacingBoundsError::SurfaceDimTooLarge { axis: 'H', .. })
    ));
    assert_eq!(
        checked_surface_pixel_count_pure(MAX_SURFACE_DIM, MAX_SURFACE_DIM),
        Ok((MAX_SURFACE_DIM as u64) * (MAX_SURFACE_DIM as u64))
    );
    assert!(checked_surface_pixel_count_pure(u32::MAX, u32::MAX).is_err());

    assert_eq!(clamp_target_fps_pure(0), MIN_TARGET_FPS);
    assert_eq!(clamp_target_fps_pure(u32::MAX), MAX_TARGET_FPS);
    let b_lo = frame_budget_us_for_fps_pure(MIN_TARGET_FPS);
    let b_hi = frame_budget_us_for_fps_pure(MAX_TARGET_FPS);
    assert!(b_lo >= b_hi);
    assert!(is_frame_within_pacing_budget_pure(b_hi, MAX_TARGET_FPS));
    assert!(!is_frame_within_pacing_budget_pure(
        b_lo + 1,
        MIN_TARGET_FPS
    ));
}

#[test]
fn hosiery_uniform_and_pass_descriptors_reject_extreme_inputs() {
    let spec = HosieryWeaveKind::DiamondFishnet.default_spec();
    for bad_cov in [0.0_f32, -1.0, f32::NAN, f32::INFINITY] {
        assert!(build_hosiery_uniform_block(&spec, bad_cov).is_err());
    }
    let block = build_hosiery_uniform_block(&spec, 1.0e25).expect("huge finite coverage clamps");
    assert!(block.moire_filter_strength.is_finite());
    assert!((0.0..=1.0).contains(&block.moire_filter_strength));
    assert!(block.mip_bias_ev.is_finite());
    assert_eq!(block.as_bytes().len(), HOSIERY_UNIFORM_BLOCK_SIZE);

    let mut oversized_plan =
        plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 2);
    oversized_plan.width = MAX_SURFACE_DIM + 1;
    assert!(compile_pass_descriptors(&oversized_plan).is_err());

    let valid_plan =
        plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 2);
    let compiled = compile_pass_descriptors(&valid_plan).expect("valid webgpu graph");
    assert!(compiled.webgpu_compatible);
    assert!(compiled.total_estimated_ms.is_finite());
}
