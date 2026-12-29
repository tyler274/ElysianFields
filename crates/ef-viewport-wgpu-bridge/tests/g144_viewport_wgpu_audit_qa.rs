#![forbid(unsafe_code)]

use ef_render_viewport_plan::HosieryWeaveKind;
use ef_viewport_wgpu_bridge::{
    BridgeError, HOSIERY_UNIFORM_BLOCK_SIZE, MAX_SURFACE_DIM, MAX_TARGET_FPS, MIN_SURFACE_DIM,
    MIN_TARGET_FPS, SurfacePacingBoundsError, build_hosiery_uniform_block,
    checked_surface_pixel_count_pure, clamp_surface_size_pure, clamp_target_fps_pure,
    frame_budget_us_for_fps_pure, is_frame_within_pacing_budget_pure, validate_surface_size_pure,
};

#[test]
fn hosiery_uniform_block_rejects_non_finite_and_non_positive_coverage() {
    let spec = HosieryWeaveKind::DiamondFishnet.default_spec();
    for bad in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            build_hosiery_uniform_block(&spec, bad),
            Err(BridgeError::InvalidCoveragePx(_))
        ));
    }

    let ok = build_hosiery_uniform_block(&spec, 4.0).expect("valid uniform");
    assert_eq!(ok.as_bytes().len(), HOSIERY_UNIFORM_BLOCK_SIZE);
    assert!(ok.moire_filter_strength.is_finite());
    assert!(ok.mip_bias_ev.is_finite());
}

#[test]
fn surface_dimensions_and_frame_pacing_budgets_enforce_bounds() {
    assert_eq!(
        clamp_surface_size_pure(0, u32::MAX),
        (MIN_SURFACE_DIM, MAX_SURFACE_DIM)
    );
    assert!(matches!(
        validate_surface_size_pure(0, 720),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' })
    ));
    assert!(matches!(
        validate_surface_size_pure(1920, MAX_SURFACE_DIM + 1),
        Err(SurfacePacingBoundsError::SurfaceDimTooLarge { axis: 'H', .. })
    ));
    assert_eq!(
        checked_surface_pixel_count_pure(1920, 1080),
        Ok(2_073_600_u64)
    );

    assert_eq!(clamp_target_fps_pure(0), MIN_TARGET_FPS);
    assert_eq!(clamp_target_fps_pure(u32::MAX), MAX_TARGET_FPS);
    let budget_60 = frame_budget_us_for_fps_pure(60);
    assert!(is_frame_within_pacing_budget_pure(budget_60, 60));
    assert!(!is_frame_within_pacing_budget_pure(budget_60 + 1, 60));
}
