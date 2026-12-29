//! G146.54 E2E QA suite for `ef-diff-render`:
//! - Non-finite HDR frames and thresholds fail closed
//! - Pixel conservation and checked totals reject `u64::MAX` overflow

#![forbid(unsafe_code)]

use ef_diff_render::metrics::MAX_FINITE_PSNR_DB;
use ef_diff_render::{
    RenderDiffThreshold, RgbaF32Frame, RgbaFrame, checked_pixel_total_pure, compare_frames,
    validate_pixel_conservation_pure,
};

#[test]
fn render_diff_fails_closed_on_non_finite_hdr_and_pixel_overflow() {
    let frame = RgbaFrame::filled(8, 8, [32, 64, 96, 255]).expect("frame");
    let thresh = RenderDiffThreshold::strict_cross_tier();
    let ok = compare_frames("ident", &frame, &frame, None, &thresh).expect("ident");
    assert!(ok.passed);
    assert_eq!(ok.metrics.psnr_db, MAX_FINITE_PSNR_DB);

    let mut hdr_px = vec![[0.25_f32, 0.5, 0.75, 1.0]; 64];
    hdr_px[0][0] = f32::NAN;
    hdr_px[1][1] = 1.0e25;
    let hdr = RgbaF32Frame::new(8, 8, hdr_px).expect("hdr");
    let res = compare_frames("hdr-nan", &frame, &frame, Some(&hdr), &thresh).expect("hdr");
    assert!(!res.passed);
    assert!(res.metrics.nan_or_inf_count >= 1);

    let mut bad_thresh = thresh;
    bad_thresh.min_psnr_db = f32::INFINITY;
    assert!(compare_frames("bad-t", &frame, &frame, None, &bad_thresh).is_err());

    assert!(checked_pixel_total_pure(u32::MAX, u32::MAX).is_err());
    assert!(validate_pixel_conservation_pure(u64::MAX, 1, u64::MAX).is_err());
}
