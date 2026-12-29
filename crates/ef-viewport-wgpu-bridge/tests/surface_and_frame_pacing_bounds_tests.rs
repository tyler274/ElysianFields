//! Integration tests for WebGPU-safe surface dimension clamping, overflow-safe
//! pixel counting, and pure-integer frame-pacing FPS / microsecond budgets.

use ef_viewport_wgpu_bridge::{
    DEFAULT_TARGET_FPS, MAX_SURFACE_DIM, MAX_TARGET_FPS, MIN_SURFACE_DIM, MIN_TARGET_FPS,
    SurfacePacingBoundsError, checked_surface_pixel_count_pure, clamp_surface_size_pure,
    clamp_target_fps_pure, frame_budget_us_for_fps_pure, is_frame_within_pacing_budget_pure,
    validate_surface_size_pure,
};

#[test]
fn surface_dimensions_and_pixel_count_enforce_webgpu_limits() {
    assert_eq!(
        clamp_surface_size_pure(0, 12_000),
        (MIN_SURFACE_DIM, MAX_SURFACE_DIM)
    );
    assert_eq!(
        validate_surface_size_pure(0, 1080),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' })
    );
    assert_eq!(
        validate_surface_size_pure(1920, MAX_SURFACE_DIM + 1),
        Err(SurfacePacingBoundsError::SurfaceDimTooLarge {
            axis: 'H',
            value: MAX_SURFACE_DIM + 1,
            max: MAX_SURFACE_DIM,
        })
    );
    assert_eq!(checked_surface_pixel_count_pure(1920, 1080), Ok(2_073_600));
    assert_eq!(
        checked_surface_pixel_count_pure(MAX_SURFACE_DIM, MAX_SURFACE_DIM),
        Ok(67_108_864)
    );
}

#[test]
fn frame_pacing_fps_and_us_budget_behave_monotonically() {
    assert_eq!(clamp_target_fps_pure(0), MIN_TARGET_FPS);
    assert_eq!(
        clamp_target_fps_pure(DEFAULT_TARGET_FPS),
        DEFAULT_TARGET_FPS
    );
    assert_eq!(clamp_target_fps_pure(500), MAX_TARGET_FPS);

    let b30 = frame_budget_us_for_fps_pure(30);
    let b60 = frame_budget_us_for_fps_pure(60);
    let b120 = frame_budget_us_for_fps_pure(120);
    assert_eq!(b60, 16_666);
    assert!(b30 > b60 && b60 > b120);

    assert!(is_frame_within_pacing_budget_pure(16_666, 60));
    assert!(!is_frame_within_pacing_budget_pure(16_667, 60));
}
