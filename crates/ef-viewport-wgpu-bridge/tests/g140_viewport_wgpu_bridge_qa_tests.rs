#![forbid(unsafe_code)]

use ef_viewport_wgpu_bridge::{
    BridgeError, DEFAULT_TARGET_FPS, HOSIERY_UNIFORM_BLOCK_SIZE, MAX_SURFACE_DIM, MAX_TARGET_FPS,
    MIN_SURFACE_DIM, MIN_TARGET_FPS, SurfacePacingBoundsError, TextureFormatDesc,
    build_wgpu_pass_descriptors_showcase, checked_surface_pixel_count_pure, clamp_surface_dim_pure,
    clamp_surface_size_pure, clamp_target_fps_pure, frame_budget_us_for_fps_pure,
    is_frame_within_pacing_budget_pure, validate_pass_descriptors, validate_surface_size_pure,
};

#[test]
fn surface_resolution_dpr_resize_and_saturation_stay_bounded() {
    assert_eq!(clamp_surface_dim_pure(0), MIN_SURFACE_DIM);
    assert_eq!(clamp_surface_dim_pure(u32::MAX), MAX_SURFACE_DIM);
    assert_eq!(
        clamp_surface_size_pure(0, u32::MAX),
        (MIN_SURFACE_DIM, MAX_SURFACE_DIM)
    );

    // Representative logical sizes scaled by 1x, 2x, 3x, and saturating DPR factors.
    let base_sizes = [(640_u32, 360_u32), (1280, 720), (1920, 1080), (3840, 2160)];
    for (bw, bh) in base_sizes {
        for dpr in [1_u32, 2, 3, u32::MAX] {
            let scaled_w = bw.saturating_mul(dpr);
            let scaled_h = bh.saturating_mul(dpr);
            let (cw, ch) = clamp_surface_size_pure(scaled_w, scaled_h);
            assert!((MIN_SURFACE_DIM..=MAX_SURFACE_DIM).contains(&cw));
            assert!((MIN_SURFACE_DIM..=MAX_SURFACE_DIM).contains(&ch));
            assert_eq!(validate_surface_size_pure(cw, ch), Ok((cw, ch)));
            let pixels = checked_surface_pixel_count_pure(cw, ch).expect("clamped pixels fit u64");
            assert_eq!(pixels, u64::from(cw) * u64::from(ch));
        }
    }

    assert_eq!(
        validate_surface_size_pure(0, 720),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' })
    );
    assert_eq!(
        validate_surface_size_pure(1280, 0),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'H' })
    );
    assert_eq!(
        validate_surface_size_pure(MAX_SURFACE_DIM + 1, 720),
        Err(SurfacePacingBoundsError::SurfaceDimTooLarge {
            axis: 'W',
            value: MAX_SURFACE_DIM + 1,
            max: MAX_SURFACE_DIM,
        })
    );
}

#[test]
fn frame_pacing_budgets_and_format_descriptors_are_monotonic_and_strict() {
    assert_eq!(clamp_target_fps_pure(0), MIN_TARGET_FPS);
    assert_eq!(
        clamp_target_fps_pure(DEFAULT_TARGET_FPS),
        DEFAULT_TARGET_FPS
    );
    assert_eq!(clamp_target_fps_pure(u32::MAX), MAX_TARGET_FPS);

    let mut prev_budget = u64::MAX;
    for fps in [30_u32, 60, 120, 240] {
        let budget = frame_budget_us_for_fps_pure(fps);
        assert!(budget > 0 && budget < prev_budget);
        assert!(is_frame_within_pacing_budget_pure(budget, fps));
        assert!(!is_frame_within_pacing_budget_pure(budget + 1, fps));
        prev_budget = budget;
    }

    // All texture format descriptors partition cleanly into color vs depth.
    assert_eq!(TextureFormatDesc::ALL.len(), 5);
    for fmt in TextureFormatDesc::ALL {
        assert!(!fmt.label().is_empty());
        assert!(fmt.bytes_per_pixel() >= 4);
        assert_ne!(fmt.is_depth(), fmt.is_color());
    }
    assert!(TextureFormatDesc::Depth32Float.is_depth());
    assert!(TextureFormatDesc::Rgba8UnormSrgb.is_color());
    assert!(TextureFormatDesc::Rgba16Float.is_color());
}

#[test]
fn cross_platform_pass_graph_webgpu_compatibility_and_format_mismatch_rejection() {
    let report_a = build_wgpu_pass_descriptors_showcase();
    let report_b = build_wgpu_pass_descriptors_showcase();

    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert!(report_a.all_webgpu_checks_passed);
    assert!(report_a.webgpu.webgpu_compatible);
    assert_eq!(report_a.hosiery_uniform_bytes, HOSIERY_UNIFORM_BLOCK_SIZE);
    assert_eq!(
        report_a.desktop.execution_order.len(),
        report_a.desktop.passes.len()
    );
    assert_eq!(
        report_a.mobile.execution_order.len(),
        report_a.mobile.passes.len()
    );
    assert_eq!(
        report_a.webgpu.execution_order.len(),
        report_a.webgpu.passes.len()
    );

    // Mutate a color attachment into Depth32Float and verify fail-closed rejection.
    let mut bad_passes = report_a.desktop.passes.clone();
    if let Some(pass) = bad_passes
        .iter_mut()
        .find(|p| !p.color_attachments.is_empty())
    {
        pass.color_attachments[0].format = TextureFormatDesc::Depth32Float;
        assert!(matches!(
            validate_pass_descriptors(report_a.desktop.target, &bad_passes),
            Err(BridgeError::IncompatibleAttachmentFormat { .. })
        ));
    } else {
        panic!("desktop showcase must contain at least one color attachment");
    }
}
