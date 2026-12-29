//! Integration tests for `ef_desktop_wasm_runner::canvas_and_frame_step_bounds`.

use ef_desktop_wasm_runner::{
    DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, DEFAULT_DPR_SCALE_BPS, DEFAULT_FRAME_STEP_US,
    DESKTOP_WASM_BOUNDS_KANI_HARNESS_COUNT, MAX_CANVAS_DIM, MAX_DPR_SCALE_BPS, MAX_FRAME_STEP_US,
    MIN_CANVAS_DIM, MIN_DPR_SCALE_BPS, MIN_FRAME_STEP_US, RunnerBoundsError, clamp_canvas_dim,
    clamp_canvas_resolution, clamp_dpr_scale_bps, clamp_frame_step_us,
    compute_canvas_metrics_clamped, default_desktop_canvas_metrics,
    scale_canvas_dim_by_dpr_clamped, validate_canvas_and_step_params,
};

#[test]
fn canvas_dimensions_and_dpr_scaling_bounds_hold() {
    assert_eq!(DESKTOP_WASM_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_canvas_dim(0), MIN_CANVAS_DIM);
    assert_eq!(clamp_canvas_dim(u32::MAX), MAX_CANVAS_DIM);
    assert_eq!(clamp_dpr_scale_bps(0), MIN_DPR_SCALE_BPS);
    assert_eq!(clamp_dpr_scale_bps(u32::MAX), MAX_DPR_SCALE_BPS);

    let res = clamp_canvas_resolution(0, 99_999);
    assert_eq!(res.width, MIN_CANVAS_DIM);
    assert_eq!(res.height, MAX_CANVAS_DIM);

    let defaults = default_desktop_canvas_metrics();
    assert_eq!(defaults.logical_width, DEFAULT_DESKTOP_WIDTH);
    assert_eq!(defaults.logical_height, DEFAULT_DESKTOP_HEIGHT);
    assert_eq!(defaults.dpr_bps, DEFAULT_DPR_SCALE_BPS);
    assert_eq!(defaults.physical_width, DEFAULT_DESKTOP_WIDTH);
    assert_eq!(defaults.physical_height, DEFAULT_DESKTOP_HEIGHT);

    assert_eq!(scale_canvas_dim_by_dpr_clamped(1_000, 20_000), 2_000);
    assert_eq!(
        scale_canvas_dim_by_dpr_clamped(MAX_CANVAS_DIM, MAX_DPR_SCALE_BPS),
        MAX_CANVAS_DIM
    );

    let hidpi = compute_canvas_metrics_clamped(1_280, 720, 15_000);
    assert_eq!(hidpi.physical_width, 1_920);
    assert_eq!(hidpi.physical_height, 1_080);
    assert_eq!(hidpi.pixel_count_u64, 1_920 * 1_080);
}

#[test]
fn frame_step_budget_clamping_and_validation_fail_closed() {
    assert_eq!(clamp_frame_step_us(0), MIN_FRAME_STEP_US);
    assert_eq!(
        clamp_frame_step_us(DEFAULT_FRAME_STEP_US),
        DEFAULT_FRAME_STEP_US
    );
    assert_eq!(clamp_frame_step_us(u64::MAX), MAX_FRAME_STEP_US);

    assert_eq!(
        validate_canvas_and_step_params(0, 720, 10_000, 16_667),
        Err(RunnerBoundsError::InvalidCanvasDimension {
            width: 0,
            height: 720,
        })
    );
    assert_eq!(
        validate_canvas_and_step_params(1_280, 720, 4_999, 16_667),
        Err(RunnerBoundsError::DprScaleOutOfRange { dpr_bps: 4_999 })
    );
    assert_eq!(
        validate_canvas_and_step_params(1_280, 720, 10_000, 999),
        Err(RunnerBoundsError::FrameStepOutOfRange { step_us: 999 })
    );

    let (metrics, step) =
        validate_canvas_and_step_params(1_280, 720, 10_000, 16_667).expect("valid runner params");
    assert_eq!(metrics.pixel_count_u64, 1_280 * 720);
    assert_eq!(step, 16_667);
}
