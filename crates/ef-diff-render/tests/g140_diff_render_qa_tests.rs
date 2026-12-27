#![forbid(unsafe_code)]

//! Additional QA coverage for `ef-diff-render`:
//! frame/HDR buffer validation, color sanitization, metric error axes,
//! pixel-tolerance bounds, canonical scene parameter guards, and suite determinism.

use ef_diff_render::{
    BPS_SCALE, CanonicalDiffScene, DiffRenderError, MAX_FRAME_PIXELS, MAX_PIXEL_CHANNEL_DELTA,
    PixelBoundsError, RenderDiffSuiteConfig, RenderDiffThreshold, RenderMode, RgbaF32Frame,
    RgbaFrame, checked_pixel_total_pure, compare_frames, error_budget_bps_pure,
    evaluate_frame_pixel_bounds, fnv1a_frame_hash, linear_to_srgb, render_canonical_scene,
    render_diff_heatmap_png, run_render_diff_suite, srgb_to_oklab, validate_error_budget_pure,
    validate_pixel_conservation_pure,
};

#[test]
fn frame_buffer_bounds_color_sanitization_and_hash_sensitivity() {
    // Zero, overflow, and mismatched pixel counts are rejected.
    assert!(matches!(
        RgbaFrame::new(0, 4, Vec::new()),
        Err(DiffRenderError::InvalidBuffer { .. })
    ));
    assert!(matches!(
        RgbaFrame::filled(u32::MAX, u32::MAX, [0, 0, 0, 255]),
        Err(DiffRenderError::InvalidBuffer { .. })
    ));
    assert!(matches!(
        RgbaFrame::new(2, 2, vec![[0, 0, 0, 255]; 3]),
        Err(DiffRenderError::InvalidBuffer {
            expected_len: 4,
            actual_len: 3,
            ..
        })
    ));

    // Row-major get bounds check and dimension-sensitive FNV-1a hashing.
    let f_2x4 = RgbaFrame::new(
        2,
        4,
        vec![
            [1, 0, 0, 255],
            [2, 0, 0, 255],
            [3, 0, 0, 255],
            [4, 0, 0, 255],
            [5, 0, 0, 255],
            [6, 0, 0, 255],
            [7, 0, 0, 255],
            [8, 0, 0, 255],
        ],
    )
    .expect("valid 2x4 frame");
    let f_4x2 = RgbaFrame::new(4, 2, f_2x4.pixels.clone()).expect("valid 4x2 frame");
    assert_eq!(f_2x4.get(1, 0), Some([2, 0, 0, 255]));
    assert_eq!(f_2x4.get(0, 3), Some([7, 0, 0, 255]));
    assert_eq!(f_2x4.get(2, 0), None);
    assert_eq!(f_2x4.get(0, 4), None);
    assert_ne!(fnv1a_frame_hash(&f_2x4), fnv1a_frame_hash(&f_4x2));

    let mut f_2x4_mut = f_2x4.clone();
    f_2x4_mut.pixels[7][0] = 9;
    assert_ne!(fnv1a_frame_hash(&f_2x4), fnv1a_frame_hash(&f_2x4_mut));

    // Non-finite and out-of-range colors sanitize cleanly.
    assert_eq!(linear_to_srgb(f32::NAN), 0);
    assert_eq!(linear_to_srgb(f32::INFINITY), 0);
    assert_eq!(linear_to_srgb(f32::NEG_INFINITY), 0);
    assert_eq!(linear_to_srgb(-5.0), 0);
    assert_eq!(linear_to_srgb(5.0), 255);
    let lab = srgb_to_oklab([f32::NAN, f32::INFINITY, -1.0]);
    assert!(lab.iter().all(|c| c.is_finite()));

    let all_non_finite = RgbaF32Frame::new(
        2,
        1,
        vec![
            [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN],
            [f32::NAN, f32::NAN, f32::NAN, f32::NAN],
        ],
    )
    .expect("valid HDR buffer shape");
    assert!(all_non_finite.has_non_finite());
    assert_eq!(all_non_finite.count_non_finite(), 2);
    assert_eq!(all_non_finite.max_channel(), 0.0);
}

#[test]
fn metric_thresholds_hdr_mismatch_1x1_and_pixel_bounds() {
    let px_black = RgbaFrame::filled(1, 1, [0, 0, 0, 255]).expect("1x1 black");
    let px_white = RgbaFrame::filled(1, 1, [255, 255, 255, 255]).expect("1x1 white");

    // Invalid threshold values fail closed.
    let bad_thresholds = [
        RenderDiffThreshold {
            min_psnr_db: f32::NAN,
            ..RenderDiffThreshold::strict_cross_tier()
        },
        RenderDiffThreshold {
            min_ssim: f32::INFINITY,
            ..RenderDiffThreshold::strict_cross_tier()
        },
        RenderDiffThreshold {
            max_perceptual_err: -0.01,
            ..RenderDiffThreshold::strict_cross_tier()
        },
        RenderDiffThreshold {
            max_outlier_pixel_pct: 100.1,
            ..RenderDiffThreshold::strict_cross_tier()
        },
        RenderDiffThreshold {
            max_outlier_pixel_pct: -1.0,
            ..RenderDiffThreshold::strict_cross_tier()
        },
    ];
    for th in bad_thresholds {
        assert!(matches!(
            compare_frames("bad_th", &px_black, &px_black, None, &th),
            Err(DiffRenderError::InvalidParameter(_))
        ));
    }

    // HDR dimension mismatch rejected cleanly.
    let wrong_hdr = RgbaF32Frame::new(2, 1, vec![[0.0, 0.0, 0.0, 1.0]; 2]).expect("2x1 hdr");
    assert!(matches!(
        compare_frames(
            "hdr_dim_mismatch",
            &px_black,
            &px_black,
            Some(&wrong_hdr),
            &RenderDiffThreshold::strict_cross_tier(),
        ),
        Err(DiffRenderError::DimensionMismatch {
            expected_width: 1,
            expected_height: 1,
            actual_width: 2,
            actual_height: 1,
        })
    ));

    // 1x1 black vs white triggers PSNR, SSIM, perceptual, outlier, and HDR failure reasons.
    let nan_hdr = RgbaF32Frame::new(1, 1, vec![[f32::NAN, 0.0, 0.0, 1.0]]).expect("1x1 nan hdr");
    let report = compare_frames(
        "black_vs_white_1x1",
        &px_black,
        &px_white,
        Some(&nan_hdr),
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("1x1 comparison succeeds");
    assert!(!report.passed);
    assert_eq!(report.failure_reasons.len(), 5);
    assert_eq!(report.metrics.nan_or_inf_count, 1);
    assert_eq!(report.metrics.max_channel_delta, 255);
    assert_eq!(report.metrics.outlier_pixel_pct, 100.0);
    assert!(report.metrics.psnr_db.is_finite());
    assert!(report.metrics.ssim.is_finite());

    // Heatmap rejects dimension mismatch.
    let two_by_one = RgbaFrame::filled(2, 1, [0, 0, 0, 255]).expect("2x1");
    assert!(matches!(
        render_diff_heatmap_png(&px_black, &two_by_one),
        Err(DiffRenderError::DimensionMismatch { .. })
    ));

    // Pure-integer pixel bounds: InvalidPixelBufferLength, EmptyFrame, budget clamping, conservation.
    let mut bad_buf = px_black.clone();
    bad_buf.pixels.clear();
    assert_eq!(
        evaluate_frame_pixel_bounds(&bad_buf, &px_black, 0, BPS_SCALE),
        Err(PixelBoundsError::InvalidPixelBufferLength)
    );
    assert_eq!(
        checked_pixel_total_pure(MAX_FRAME_PIXELS as u32, 2),
        Err(PixelBoundsError::PixelCountExceeded {
            total_pixels: MAX_FRAME_PIXELS * 2,
            max_pixels: MAX_FRAME_PIXELS,
        })
    );
    assert_eq!(
        validate_pixel_conservation_pure(2, 3, 6),
        Err(PixelBoundsError::PixelConservationMismatch {
            mismatch: 2,
            matching: 3,
            total_pixels: 6,
        })
    );
    assert_eq!(
        validate_error_budget_pure(10, 10, BPS_SCALE + 500),
        Ok(BPS_SCALE)
    );
    assert_eq!(error_budget_bps_pure(1, 3), 3_333);
    let summary_zero_tol = evaluate_frame_pixel_bounds(&px_black, &px_white, 0, BPS_SCALE)
        .expect("full budget accepts black vs white");
    assert_eq!(summary_zero_tol.mismatch_pixels, 1);
    assert_eq!(summary_zero_tol.matching_pixels, 0);
    assert!(summary_zero_tol.is_conserved());
    let summary_max_tol =
        evaluate_frame_pixel_bounds(&px_black, &px_white, MAX_PIXEL_CHANNEL_DELTA, 0)
            .expect("255 tolerance absorbs 255 delta");
    assert_eq!(summary_max_tol.mismatch_pixels, 0);
    assert_eq!(summary_max_tol.matching_pixels, 1);
    assert_eq!(summary_max_tol.error_bps, 0);
}

#[test]
fn canonical_scene_and_suite_guards_and_hash_determinism() {
    for bad_res in [0, 1025] {
        assert!(matches!(
            render_canonical_scene(
                CanonicalDiffScene::CardFoilTabletop,
                RenderMode::SupersampledReference,
                bad_res,
                0.0,
            ),
            Err(DiffRenderError::InvalidResolution(r)) if r == bad_res
        ));
        assert!(matches!(
            run_render_diff_suite(&RenderDiffSuiteConfig {
                resolution: bad_res,
                heatmap_out_dir: None,
            }),
            Err(DiffRenderError::InvalidResolution(r)) if r == bad_res
        ));
    }

    for bad_pert in [f32::NAN, f32::INFINITY, -0.01] {
        assert!(matches!(
            render_canonical_scene(
                CanonicalDiffScene::CardFoilTabletop,
                RenderMode::SupersampledReference,
                8,
                bad_pert,
            ),
            Err(DiffRenderError::InvalidParameter(_))
        ));
    }

    // Small-resolution suite determinism and resolution-sensitive suite hash.
    let cfg_8 = RenderDiffSuiteConfig {
        resolution: 8,
        heatmap_out_dir: None,
    };
    let cfg_12 = RenderDiffSuiteConfig {
        resolution: 12,
        heatmap_out_dir: None,
    };
    let r8_a = run_render_diff_suite(&cfg_8).expect("8x8 suite run A");
    let r8_b = run_render_diff_suite(&cfg_8).expect("8x8 suite run B");
    let r12 = run_render_diff_suite(&cfg_12).expect("12x12 suite run");

    assert_eq!(r8_a.scene_reports.len(), 12);
    assert_eq!(r8_a.heatmap_files_written.len(), 0);
    assert_eq!(r8_a, r8_b);
    assert_ne!(r8_a.suite_hash, r12.suite_hash);
}
