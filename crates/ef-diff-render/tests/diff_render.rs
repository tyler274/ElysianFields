use std::fs;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ef_diff_render::{
    CanonicalDiffScene, RenderDiffSuiteConfig, RenderDiffThreshold, RenderMode, RgbaF32Frame,
    RgbaFrame, compare_frames, linear_to_srgb, oklab_delta_e, render_canonical_scene,
    render_diff_heatmap_png, run_render_diff_suite, srgb_to_linear, srgb_to_oklab,
};

#[test]
fn identical_frames_report_capped_psnr_and_unit_ssim() {
    let (frame, hdr) = render_canonical_scene(
        CanonicalDiffScene::CardFoilTabletop,
        RenderMode::SupersampledReference,
        24,
        0.0,
    )
    .expect("reference scene renders");

    let report = compare_frames(
        "identical_card",
        &frame,
        &frame,
        Some(&hdr),
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("comparison succeeds");

    assert!(report.passed, "expected pass: {:?}", report.failure_reasons);
    assert_eq!(report.metrics.psnr_db, 100.0);
    assert!(report.metrics.ssim >= 0.9999);
    assert_eq!(report.metrics.mae, 0.0);
    assert_eq!(report.metrics.rmse, 0.0);
    assert_eq!(report.metrics.max_channel_delta, 0);
    assert_eq!(report.metrics.perceptual_edge_err, 0.0);
    assert_eq!(report.metrics.outlier_pixel_pct, 0.0);
    assert_eq!(report.metrics.nan_or_inf_count, 0);
    assert_eq!(report.frame_hash_ref, report.frame_hash_cand);
}

#[test]
fn single_pixel_firefly_and_moire_perturbation_are_caught() {
    let (clean_frame, _) = render_canonical_scene(
        CanonicalDiffScene::BossSummonVfxBloom,
        RenderMode::SupersampledReference,
        16,
        0.0,
    )
    .expect("clean boss scene renders");
    let mut firefly_frame = clean_frame.clone();
    firefly_frame.pixels[8 * 16 + 8] = [255, 255, 255, 255];

    let tight = RenderDiffThreshold {
        min_psnr_db: 40.0,
        min_ssim: 0.995,
        max_perceptual_err: 0.05,
        max_outlier_pixel_pct: 0.1,
        outlier_channel_delta: 16,
    };
    let firefly_report =
        compare_frames("firefly_check", &clean_frame, &firefly_frame, None, &tight)
            .expect("firefly comparison succeeds");
    assert!(
        !firefly_report.passed,
        "firefly should fail tight threshold"
    );
    assert!(firefly_report.metrics.max_channel_delta > 16);
    assert!(firefly_report.metrics.outlier_pixel_pct > 0.1);

    let (fishnet_ref, _) = render_canonical_scene(
        CanonicalDiffScene::FishnetMoireStress,
        RenderMode::SupersampledReference,
        32,
        0.0,
    )
    .expect("clean fishnet renders");
    let (fishnet_moire, fishnet_hdr) = render_canonical_scene(
        CanonicalDiffScene::FishnetMoireStress,
        RenderMode::Tier3NeuralAssisted,
        32,
        0.65,
    )
    .expect("perturbed fishnet renders");

    let moire_report = compare_frames(
        "fishnet_moire_negative",
        &fishnet_ref,
        &fishnet_moire,
        Some(&fishnet_hdr),
        &RenderDiffThreshold::hosiery_moire_guard(),
    )
    .expect("moire comparison succeeds");
    assert!(!moire_report.passed, "moire perturbation must fail guard");
    assert!(
        moire_report.metrics.perceptual_edge_err > 0.05,
        "expected elevated perceptual edge error, got {}",
        moire_report.metrics.perceptual_edge_err
    );
}

#[test]
fn hdr_nan_and_inf_detection_fails_closed() {
    let base = RgbaFrame::filled(12, 12, [96, 112, 148, 255]).expect("base frame");
    let mut hdr_pixels = vec![[0.2, 0.3, 0.4, 1.0]; 12 * 12];
    hdr_pixels[10] = [f32::NAN, 0.2, 0.3, 1.0];
    hdr_pixels[22] = [0.1, f32::INFINITY, 0.3, 1.0];
    let hdr = RgbaF32Frame::new(12, 12, hdr_pixels).expect("hdr frame");

    assert!(hdr.has_non_finite());
    assert_eq!(hdr.count_non_finite(), 2);
    assert!((hdr.max_channel() - 1.0).abs() < 1.0e-6);

    let report = compare_frames(
        "hdr_non_finite",
        &base,
        &base,
        Some(&hdr),
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect("comparison succeeds");
    assert!(!report.passed);
    assert_eq!(report.metrics.nan_or_inf_count, 2);
    assert!(
        report
            .failure_reasons
            .iter()
            .any(|msg| msg.contains("non-finite"))
    );
}

#[test]
fn heatmap_png_has_valid_signature_and_required_chunks() {
    let (a, _) = render_canonical_scene(
        CanonicalDiffScene::HosierySheerGradient,
        RenderMode::SupersampledReference,
        16,
        0.0,
    )
    .expect("ref renders");
    let (b, _) = render_canonical_scene(
        CanonicalDiffScene::HosierySheerGradient,
        RenderMode::Tier4MobileWebGpu,
        16,
        0.35,
    )
    .expect("cand renders");

    let png = render_diff_heatmap_png(&a, &b).expect("heatmap encodes");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(png.windows(4).any(|w| w == b"IHDR"));
    assert!(png.windows(4).any(|w| w == b"IDAT"));
    assert!(png.windows(4).any(|w| w == b"IEND"));
}

#[test]
fn dimension_mismatch_is_rejected_cleanly() {
    let a = RgbaFrame::filled(8, 8, [0, 0, 0, 255]).expect("a");
    let b = RgbaFrame::filled(12, 8, [0, 0, 0, 255]).expect("b");
    let err = compare_frames(
        "mismatch",
        &a,
        &b,
        None,
        &RenderDiffThreshold::strict_cross_tier(),
    )
    .expect_err("mismatch must error");
    assert!(err.to_string().contains("dimension mismatch"));
}

#[test]
fn color_conversions_round_trip_and_oklab_distance_is_symmetric() {
    for c in [0_u8, 1, 12, 64, 127, 192, 254, 255] {
        let lin = srgb_to_linear(c);
        let rt = linear_to_srgb(lin);
        assert_eq!(c, rt, "sRGB round-trip mismatch at {c}");
    }
    let a = srgb_to_oklab([0.1, 0.2, 0.8]);
    let b = srgb_to_oklab([0.9, 0.4, 0.1]);
    assert_eq!(oklab_delta_e(a, a), 0.0);
    assert!((oklab_delta_e(a, b) - oklab_delta_e(b, a)).abs() < 1.0e-6);
    assert!(oklab_delta_e(a, b) > 0.2);
}

#[test]
fn canonical_suite_passes_cross_tier_emits_heatmaps_is_repeatable_and_json_roundtrips() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock valid")
        .as_nanos();
    let out_dir = std::env::temp_dir().join(format!("ef_diff_render_suite_{stamp}"));

    let cfg = RenderDiffSuiteConfig {
        resolution: 32,
        heatmap_out_dir: Some(out_dir.clone()),
    };

    let start = Instant::now();
    let report_a = run_render_diff_suite(&cfg).expect("suite run A succeeds");
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let report_b = run_render_diff_suite(&cfg).expect("suite run B succeeds");

    assert!(
        report_a.passed,
        "suite failed: {:?}",
        report_a
            .scene_reports
            .iter()
            .filter(|r| !r.passed)
            .collect::<Vec<_>>()
    );
    assert_eq!(report_a.scene_reports.len(), 12);
    assert_eq!(report_a.heatmap_files_written.len(), 4);
    assert_eq!(report_a.suite_hash, report_b.suite_hash);

    for r in &report_a.scene_reports {
        assert_eq!(r.metrics.nan_or_inf_count, 0);
        assert!(r.metrics.psnr_db.is_finite());
        assert!(r.metrics.ssim.is_finite());
    }

    for file_name in &report_a.heatmap_files_written {
        let bytes = fs::read(out_dir.join(file_name)).expect("heatmap file exists");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.windows(4).any(|w| w == b"IHDR"));
        assert!(bytes.windows(4).any(|w| w == b"IEND"));
    }

    let json = serde_json::to_string(&report_a).expect("serialize report");
    let decoded: ef_diff_render::RenderDiffSuiteReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(report_a, decoded);

    // Emit structured summary line visible under `--nocapture`.
    let min_psnr = report_a
        .scene_reports
        .iter()
        .map(|r| r.metrics.psnr_db)
        .fold(f32::INFINITY, f32::min);
    let min_ssim = report_a
        .scene_reports
        .iter()
        .map(|r| r.metrics.ssim)
        .fold(f32::INFINITY, f32::min);
    let max_perc = report_a
        .scene_reports
        .iter()
        .map(|r| r.metrics.perceptual_edge_err)
        .fold(0.0_f32, f32::max);
    println!(
        "SUITE_SUMMARY ms={elapsed_ms:.2} hash={:#018x} min_psnr={min_psnr:.2} min_ssim={min_ssim:.4} max_perceptual={max_perc:.4}",
        report_a.suite_hash
    );

    let _ = fs::remove_dir_all(&out_dir);
}
