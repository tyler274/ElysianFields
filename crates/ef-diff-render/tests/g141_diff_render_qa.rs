//! G141 integration QA tests for `ef-diff-render` covering identical-frame
//! PSNR capping, non-finite HDR rejection, dimension mismatch guards,
//! `min_ssim` range observation, heatmap determinism, and color round-trips.

#![forbid(unsafe_code)]

use ef_diff_render::{
    BPS_SCALE, DiffRenderError, PixelBoundsError, RenderDiffThreshold, RgbaF32Frame, RgbaFrame,
    compare_frames, evaluate_frame_pixel_bounds, linear_to_srgb, oklab_delta_e,
    render_diff_heatmap_png, srgb_to_linear, srgb_to_oklab,
};

#[test]
fn identical_frames_cap_psnr_and_unbounded_min_ssim_observation() {
    let pixels: Vec<[u8; 4]> = (0..64_u32)
        .map(|i| {
            let v = (i * 4) as u8;
            [v, 255 - v, (v / 2), 255]
        })
        .collect();
    let frame = RgbaFrame::new(8, 8, pixels).expect("8x8 frame");

    let report = compare_frames(
        "identical_8x8",
        &frame,
        &frame,
        None,
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("identical compare");
    assert!(report.passed);
    assert_eq!(report.metrics.mae, 0.0);
    assert_eq!(report.metrics.rmse, 0.0);
    assert_eq!(report.metrics.max_channel_delta, 0);
    assert!((report.metrics.psnr_db - 100.0).abs() < 1e-4);
    assert!((report.metrics.ssim - 1.0).abs() < 1e-4);
    assert_eq!(report.metrics.perceptual_edge_err, 0.0);
    assert_eq!(report.metrics.outlier_pixel_pct, 0.0);
    assert_eq!(report.metrics.nan_or_inf_count, 0);
    assert_eq!(report.frame_hash_ref, report.frame_hash_cand);

    // RenderDiffThreshold::validate enforces min_ssim within [-1.0, 1.0].
    for bad_ssim in [-1.01_f32, 1.01_f32, 2.0_f32] {
        let out_of_range = RenderDiffThreshold {
            min_ssim: bad_ssim,
            ..RenderDiffThreshold::strict_cross_tier()
        };
        assert!(matches!(
            compare_frames("ssim_oob", &frame, &frame, None, &out_of_range),
            Err(DiffRenderError::InvalidParameter(_))
        ));
    }
}

#[test]
fn hdr_inf_pixels_fail_closed_and_dimension_mismatch_rejected() {
    let ref_2x2 = RgbaFrame::filled(2, 2, [20, 40, 60, 255]).expect("2x2 ref");
    let wrong_2x1 = RgbaFrame::filled(2, 1, [20, 40, 60, 255]).expect("2x1 cand");

    assert!(matches!(
        compare_frames(
            "dim_mismatch",
            &ref_2x2,
            &wrong_2x1,
            None,
            &RenderDiffThreshold::strict_cross_tier(),
        ),
        Err(DiffRenderError::DimensionMismatch {
            expected_width: 2,
            expected_height: 2,
            actual_width: 2,
            actual_height: 1,
        })
    ));

    let hdr_infs = RgbaF32Frame::new(
        2,
        2,
        vec![
            [f32::INFINITY, 0.1, 0.2, 1.0],
            [0.1, f32::NEG_INFINITY, 0.2, 1.0],
            [0.1, 0.2, 0.3, 1.0],
            [0.1, 0.2, 0.3, 1.0],
        ],
    )
    .expect("2x2 hdr");
    let rep = compare_frames(
        "hdr_infs",
        &ref_2x2,
        &ref_2x2,
        Some(&hdr_infs),
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("compare with inf hdr");
    assert!(!rep.passed);
    assert_eq!(rep.metrics.nan_or_inf_count, 2);

    assert_eq!(
        evaluate_frame_pixel_bounds(&ref_2x2, &wrong_2x1, 0, BPS_SCALE),
        Err(PixelBoundsError::FrameDimensionMismatch)
    );

    let mut one_off = ref_2x2.clone();
    one_off.pixels[0][0] = 200;
    assert_eq!(
        evaluate_frame_pixel_bounds(&ref_2x2, &one_off, 10, 0),
        Err(PixelBoundsError::ErrorBudgetExceeded {
            error_bps: 2_500,
            max_budget_bps: 0,
        })
    );
}

#[test]
fn heatmap_png_determinism_sensitivity_and_color_math_invariants() {
    let ref_frame = RgbaFrame::filled(4, 4, [30, 60, 90, 255]).expect("4x4 ref");
    let mut cand_a = ref_frame.clone();
    cand_a.pixels[5][2] = 200;
    let mut cand_b = ref_frame.clone();
    cand_b.pixels[5][2] = 250;

    let png_1 = render_diff_heatmap_png(&ref_frame, &cand_a).expect("heatmap 1");
    let png_2 = render_diff_heatmap_png(&ref_frame, &cand_a).expect("heatmap 2");
    let png_3 = render_diff_heatmap_png(&ref_frame, &cand_b).expect("heatmap 3");
    assert_eq!(&png_1[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert_eq!(png_1, png_2);
    assert_ne!(png_1, png_3);

    assert_eq!(linear_to_srgb(srgb_to_linear(0)), 0);
    assert_eq!(linear_to_srgb(srgb_to_linear(255)), 255);
    let lab_a = srgb_to_oklab([0.2, 0.4, 0.6]);
    let lab_b = srgb_to_oklab([0.8, 0.3, 0.1]);
    assert_eq!(oklab_delta_e(lab_a, lab_a), 0.0);
    assert!((oklab_delta_e(lab_a, lab_b) - oklab_delta_e(lab_b, lab_a)).abs() < 1e-6);
}
