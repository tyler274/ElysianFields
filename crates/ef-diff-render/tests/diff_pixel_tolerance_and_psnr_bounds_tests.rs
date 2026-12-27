//! Integration tests for pure-integer pixel-delta tolerance clamping,
//! mismatch pixel conservation, and overflow-safe error-budget checks.

use ef_diff_render::{
    BPS_SCALE, DIFF_BOUNDS_KANI_HARNESS_COUNT, MAX_FRAME_PIXELS, MAX_PIXEL_CHANNEL_DELTA,
    PixelBoundsError, RenderDiffThreshold, RgbaFrame, channel_abs_delta_pure,
    checked_pixel_total_pure, clamp_pixel_delta_tolerance_pure, error_budget_bps_pure,
    evaluate_frame_pixel_bounds, pixel_exceeds_tolerance_pure, rgba_max_channel_delta_pure,
    tolerance_from_threshold, validate_error_budget_pure, validate_pixel_conservation_pure,
};

#[test]
fn tolerance_clamping_and_channel_delta_bounds_hold() {
    assert_eq!(DIFF_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_pixel_delta_tolerance_pure(0, 24), 0);
    assert_eq!(clamp_pixel_delta_tolerance_pure(12, 24), 12);
    assert_eq!(clamp_pixel_delta_tolerance_pure(300, 24), 24);
    assert_eq!(
        clamp_pixel_delta_tolerance_pure(u16::MAX, MAX_PIXEL_CHANNEL_DELTA),
        MAX_PIXEL_CHANNEL_DELTA
    );

    let strict = RenderDiffThreshold::strict_cross_tier();
    assert_eq!(
        tolerance_from_threshold(&strict),
        strict.outlier_channel_delta
    );
    assert_eq!(channel_abs_delta_pure(250, 10), 240);
    assert_eq!(channel_abs_delta_pure(10, 250), 240);

    let a = [10, 20, 30, 255];
    let b = [10, 50, 25, 255];
    assert_eq!(rgba_max_channel_delta_pure(a, b), 30);
    assert_eq!(rgba_max_channel_delta_pure(b, a), 30);
    assert!(pixel_exceeds_tolerance_pure(a, b, 29));
    assert!(!pixel_exceeds_tolerance_pure(a, b, 30));
    assert!(!pixel_exceeds_tolerance_pure(a, b, MAX_PIXEL_CHANNEL_DELTA));
}

#[test]
fn pixel_conservation_and_error_budget_are_overflow_safe() {
    assert_eq!(
        checked_pixel_total_pure(0, 10),
        Err(PixelBoundsError::EmptyFrame)
    );
    assert_eq!(checked_pixel_total_pure(16, 16), Ok(256));
    assert!(matches!(
        checked_pixel_total_pure(10_000, 10_000),
        Err(PixelBoundsError::PixelCountExceeded {
            total_pixels: 100_000_000,
            max_pixels: MAX_FRAME_PIXELS,
        })
    ));

    assert_eq!(validate_pixel_conservation_pure(3, 7, 10), Ok(10));
    assert_eq!(
        validate_pixel_conservation_pure(u64::MAX, 1, 0),
        Err(PixelBoundsError::PixelConservationMismatch {
            mismatch: u64::MAX,
            matching: 1,
            total_pixels: 0,
        })
    );

    assert_eq!(error_budget_bps_pure(0, 0), 0);
    assert_eq!(error_budget_bps_pure(10, 0), 0);
    assert_eq!(error_budget_bps_pure(1, 4), 2_500);
    assert_eq!(error_budget_bps_pure(u64::MAX, u64::MAX), BPS_SCALE);
    assert_eq!(error_budget_bps_pure(u64::MAX, 4), BPS_SCALE);
    assert_eq!(validate_error_budget_pure(1, 4, 2_500), Ok(2_500));
    assert_eq!(
        validate_error_budget_pure(1, 4, 2_499),
        Err(PixelBoundsError::ErrorBudgetExceeded {
            error_bps: 2_500,
            max_budget_bps: 2_499,
        })
    );
}

#[test]
fn evaluate_frame_pixel_bounds_checks_live_rgba_frames() {
    let reference = RgbaFrame::filled(2, 2, [100, 100, 100, 255]).expect("valid frame");
    let mut candidate_pixels = reference.pixels.clone();
    candidate_pixels[0] = [140, 100, 100, 255];
    let candidate = RgbaFrame::new(2, 2, candidate_pixels).expect("valid candidate");

    let summary = evaluate_frame_pixel_bounds(&reference, &candidate, 24, 2_500)
        .expect("1/4 mismatch fits 2500 bps");
    assert!(summary.is_conserved());
    assert_eq!(summary.total_pixels, 4);
    assert_eq!(summary.mismatch_pixels, 1);
    assert_eq!(summary.matching_pixels, 3);
    assert_eq!(summary.max_channel_delta, 40);
    assert_eq!(summary.error_bps, 2_500);

    assert_eq!(
        evaluate_frame_pixel_bounds(&reference, &candidate, 24, 2_000),
        Err(PixelBoundsError::ErrorBudgetExceeded {
            error_bps: 2_500,
            max_budget_bps: 2_000,
        })
    );

    let wrong_dim = RgbaFrame::filled(1, 4, [100, 100, 100, 255]).expect("valid frame");
    assert_eq!(
        evaluate_frame_pixel_bounds(&reference, &wrong_dim, 24, BPS_SCALE),
        Err(PixelBoundsError::FrameDimensionMismatch)
    );
}
