#![forbid(unsafe_code)]
//! Audit QA tests for `ef-diff-render` finite PSNR/SSIM metrics, non-finite
//! HDR detection, pixel conservation, and error-budget bounds.

use ef_diff_render::metrics::MAX_FINITE_PSNR_DB;
use ef_diff_render::{
    BPS_SCALE, MAX_FRAME_PIXELS, PixelBoundsError, RenderDiffThreshold, RgbaF32Frame, RgbaFrame,
    checked_pixel_total_pure, clamp_pixel_delta_tolerance_pure, compare_frames,
    error_budget_bps_pure, evaluate_frame_pixel_bounds, validate_pixel_conservation_pure,
};

#[test]
fn compare_frames_caps_identical_psnr_and_rejects_non_finite_hdr() {
    let frame = RgbaFrame::filled(8, 8, [64, 128, 192, 255]).expect("frame");
    let thresh = RenderDiffThreshold::strict_cross_tier();
    let ok = compare_frames("ident", &frame, &frame, None, &thresh).expect("compare");
    assert!(ok.passed);
    assert_eq!(ok.metrics.psnr_db, MAX_FINITE_PSNR_DB);
    assert!(ok.metrics.psnr_db.is_finite());
    assert!(ok.metrics.ssim.is_finite());
    assert_eq!(ok.metrics.nan_or_inf_count, 0);

    // Non-finite HDR pixel must fail closed.
    let mut hdr_pixels = vec![[0.25_f32, 0.5, 0.75, 1.0]; 64];
    hdr_pixels[0][1] = f32::NAN;
    hdr_pixels[1][2] = f32::INFINITY;
    let hdr = RgbaF32Frame::new(8, 8, hdr_pixels).expect("hdr");
    let bad = compare_frames("nan-hdr", &frame, &frame, Some(&hdr), &thresh).expect("compare hdr");
    assert!(!bad.passed);
    assert_eq!(bad.metrics.nan_or_inf_count, 2);

    // Non-finite threshold rejected cleanly.
    let mut bad_thresh = thresh;
    bad_thresh.min_psnr_db = f32::NAN;
    assert!(compare_frames("bad-thresh", &frame, &frame, None, &bad_thresh).is_err());
}

#[test]
fn pixel_conservation_and_error_budget_bounds_fail_closed() {
    assert_eq!(
        checked_pixel_total_pure(0, 10),
        Err(PixelBoundsError::EmptyFrame)
    );
    assert!(matches!(
        checked_pixel_total_pure(10_000, 10_000),
        Err(PixelBoundsError::PixelCountExceeded {
            max_pixels: MAX_FRAME_PIXELS,
            ..
        })
    ));
    assert_eq!(clamp_pixel_delta_tolerance_pure(u16::MAX, 20), 20);
    assert_eq!(error_budget_bps_pure(5, 0), 0);
    assert_eq!(error_budget_bps_pure(999, 10), BPS_SCALE);
    assert!(validate_pixel_conservation_pure(u64::MAX, 1, u64::MAX).is_err());

    let a = RgbaFrame::filled(4, 4, [0, 0, 0, 255]).expect("a");
    let b = RgbaFrame::filled(4, 4, [50, 0, 0, 255]).expect("b");
    assert!(matches!(
        evaluate_frame_pixel_bounds(&a, &b, 10, 0),
        Err(PixelBoundsError::ErrorBudgetExceeded { .. })
    ));
    let sum = evaluate_frame_pixel_bounds(&a, &b, 50, 0).expect("within tol");
    assert!(sum.is_conserved());
    assert_eq!(sum.mismatch_pixels, 0);
}
