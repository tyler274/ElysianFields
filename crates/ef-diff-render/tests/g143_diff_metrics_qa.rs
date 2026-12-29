//! G143 QA tests for `ef-diff-render` PSNR/MSE/SSIM finite safety,
//! zero-dim/overflow rejection, and pure-integer pixel conservation bounds.

#![forbid(unsafe_code)]

use ef_diff_render::metrics::MAX_FINITE_PSNR_DB;
use ef_diff_render::{
    DiffRenderError, MAX_FRAME_PIXELS, PixelBoundsError, RenderDiffThreshold, RgbaF32Frame,
    RgbaFrame, checked_pixel_total_pure, compare_frames, error_budget_bps_pure,
    evaluate_frame_pixel_bounds, linear_to_srgb, oklab_delta_e, render_diff_heatmap_png,
    srgb_to_oklab,
};

#[test]
fn frame_buffers_and_compare_frames_reject_zero_dim_overflow_and_bad_thresholds() {
    assert!(matches!(
        RgbaFrame::filled(0, 8, [0, 0, 0, 255]),
        Err(DiffRenderError::InvalidBuffer { .. })
    ));
    assert!(matches!(
        RgbaFrame::filled(u32::MAX, 2, [0, 0, 0, 255]),
        Err(DiffRenderError::InvalidBuffer { .. })
    ));
    assert!(matches!(
        checked_pixel_total_pure(10_000, 10_000),
        Err(PixelBoundsError::PixelCountExceeded {
            max_pixels: MAX_FRAME_PIXELS,
            ..
        })
    ));

    let a = RgbaFrame::filled(8, 8, [100, 120, 140, 255]).expect("valid frame");
    let b = RgbaFrame::filled(4, 4, [100, 120, 140, 255]).expect("valid frame");
    let thr = RenderDiffThreshold::strict_cross_tier();
    assert!(matches!(
        compare_frames("mismatch", &a, &b, None, &thr),
        Err(DiffRenderError::DimensionMismatch { .. })
    ));

    for bad_ssim in [f32::NAN, f32::INFINITY, -1.1, 1.1] {
        let mut bad_thr = thr;
        bad_thr.min_ssim = bad_ssim;
        assert!(compare_frames("bad_thr", &a, &a, None, &bad_thr).is_err());
    }
    let mut bad_psnr = thr;
    bad_psnr.min_psnr_db = f32::NAN;
    assert!(compare_frames("bad_psnr", &a, &a, None, &bad_psnr).is_err());
}

#[test]
fn identical_tiny_and_non_finite_hdr_frames_report_finite_metrics() {
    let one = RgbaFrame::filled(1, 1, [64, 128, 192, 255]).expect("1x1 frame");
    let thr = RenderDiffThreshold::strict_cross_tier();
    let report = compare_frames("tiny", &one, &one, None, &thr).expect("compare ok");
    assert!(report.passed);
    assert_eq!(report.metrics.mae, 0.0);
    assert_eq!(report.metrics.rmse, 0.0);
    assert_eq!(report.metrics.psnr_db, MAX_FINITE_PSNR_DB);
    assert!((report.metrics.ssim - 1.0).abs() < 1.0e-5);
    assert_eq!(report.metrics.nan_or_inf_count, 0);

    // Non-finite HDR candidate fails closed while keeping all numeric metrics finite.
    let hdr_bad = RgbaF32Frame::new(
        2,
        2,
        vec![
            [f32::NAN, 0.5, 0.5, 1.0],
            [f32::INFINITY, 0.2, 0.2, 1.0],
            [0.3, f32::NEG_INFINITY, 0.3, 1.0],
            [0.1, 0.2, 0.3, 1.0],
        ],
    )
    .expect("hdr frame");
    let srgb = RgbaFrame::filled(2, 2, [100, 100, 100, 255]).expect("2x2 frame");
    let hdr_rep = compare_frames("hdr_bad", &srgb, &srgb, Some(&hdr_bad), &thr).expect("ok");
    assert!(!hdr_rep.passed);
    assert_eq!(hdr_rep.metrics.nan_or_inf_count, 3);
    assert!(hdr_rep.metrics.psnr_db.is_finite());
    assert!(hdr_rep.metrics.ssim.is_finite());

    assert_eq!(linear_to_srgb(f32::NAN), 0);
    assert_eq!(linear_to_srgb(f32::INFINITY), 0);
    assert!(
        srgb_to_oklab([f32::NAN, 0.5, f32::INFINITY])
            .iter()
            .all(|v| v.is_finite())
    );
    assert_eq!(oklab_delta_e([f32::NAN, 0.0, 0.0], [0.0, 0.0, 0.0]), 0.0);

    let png = render_diff_heatmap_png(&srgb, &srgb).expect("heatmap png ok");
    assert!(png.starts_with(&[137, 80, 78, 71]));
}

#[test]
fn pure_integer_pixel_conservation_and_error_budget_bounds() {
    let ref_f = RgbaFrame::filled(4, 4, [10, 20, 30, 255]).expect("ref");
    let mut cand_px = ref_f.pixels.clone();
    cand_px[0] = [200, 20, 30, 255];
    let cand_f = RgbaFrame::new(4, 4, cand_px).expect("cand");

    let summary = evaluate_frame_pixel_bounds(&ref_f, &cand_f, 16, 1_000).expect("within budget");
    assert!(summary.is_conserved());
    assert_eq!(summary.mismatch_pixels, 1);
    assert_eq!(summary.matching_pixels, 15);
    assert_eq!(summary.max_channel_delta, 190);
    assert_eq!(error_budget_bps_pure(0, 0), 0);
    assert_eq!(error_budget_bps_pure(99, 10), 10_000);
}
