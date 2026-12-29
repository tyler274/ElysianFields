#![forbid(unsafe_code)]

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, FrameGenMode, FrameGenRequest, MAX_DIMENSION_PX, MAX_JITTER_PHASE_COUNT,
    MAX_STYLE_LOCK_BPS, QualityPreset, StreamlineBridgeError, UpscalerBackend,
    default_latency_cap_ms, estimate_end_to_end_latency_ms, estimate_framegen_overhead_ms,
    estimate_framegen_vram_mb, generate_halton_jitter_sequence, halton_value,
    plan_frame_generation, run_upscaler_framegen_showcase, validate_dlss5_guide_scalars,
    validate_resolution,
};

#[test]
fn resolution_and_halton_jitter_bounds_fail_closed() {
    assert!(validate_resolution(0, 1080).is_err());
    assert!(validate_resolution(1920, 0).is_err());
    assert!(validate_resolution(MAX_DIMENSION_PX + 1, 1080).is_err());
    assert!(validate_resolution(1920, MAX_DIMENSION_PX + 1).is_err());
    assert!(validate_resolution(MAX_DIMENSION_PX, MAX_DIMENSION_PX).is_ok());

    assert_eq!(halton_value(0, 2), 0.0);
    assert_eq!(halton_value(5, 0), 0.0);
    assert_eq!(halton_value(5, 1), 0.0);
    for idx in 1..=32 {
        let h2 = halton_value(idx, 2);
        let h3 = halton_value(idx, 3);
        assert!(h2.is_finite() && (0.0..1.0).contains(&h2));
        assert!(h3.is_finite() && (0.0..1.0).contains(&h3));
    }

    assert!(generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 0).is_err());
    assert!(
        generate_halton_jitter_sequence(
            QualityPreset::Quality,
            1920,
            1080,
            MAX_JITTER_PHASE_COUNT + 1,
        )
        .is_err()
    );
    let seq = generate_halton_jitter_sequence(QualityPreset::Balanced, 3840, 2160, 16)
        .expect("valid jitter sequence");
    assert_eq!(seq.samples.len(), 16);
    for s in &seq.samples {
        assert!(
            s.render_offset_px
                .iter()
                .all(|v| v.is_finite() && (-0.5..=0.5).contains(v))
        );
        assert!(s.scaled_offset_px.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn framegen_vram_overhead_and_latency_stay_bounded_on_extreme_inputs() {
    let caps = BackendCapabilities::desktop_rtx();
    for mode in [
        FrameGenMode::Disabled,
        FrameGenMode::Interpolated2x,
        FrameGenMode::Interpolated3x,
    ] {
        let vram = estimate_framegen_vram_mb(mode, u32::MAX, u32::MAX);
        assert!(vram > 0 || mode == FrameGenMode::Disabled);
        let oh = estimate_framegen_overhead_ms(mode, u32::MAX, u32::MAX);
        assert!(oh.is_finite() && oh >= 0.0);

        let lat = estimate_end_to_end_latency_ms(mode, f32::NAN, -5.0, 1920, 1080, 0, true);
        assert!(lat.is_finite() && lat >= 0.0);
    }

    assert!(default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt) > 0.0);
    assert!(default_latency_cap_ms(PlatformRenderTarget::MobileHybridRt) > 0.0);
    assert!(default_latency_cap_ms(PlatformRenderTarget::BrowserWebGpuPbr) > 0.0);

    // Non-finite latency overflow inside plan_frame_generation fails closed.
    let overflow_req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated3x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: f32::MAX,
        upscale_ms: 1.0,
        base_vram_mb: 1024,
        upscaler_vram_mb: 96,
        max_latency_cap_ms: 35.0,
        queue_depth: u32::MAX,
    };
    assert!(plan_frame_generation(&overflow_req, &caps).is_err());

    // Over-budget base+upscaler VRAM fails closed immediately.
    let vram_req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated2x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 8.0,
        upscale_ms: 1.0,
        base_vram_mb: u32::MAX,
        upscaler_vram_mb: u32::MAX,
        max_latency_cap_ms: 35.0,
        queue_depth: 1,
    };
    assert!(plan_frame_generation(&vram_req, &caps).is_err());

    // Tight VRAM forces fail-closed step-down and preserves budget invariant.
    let mut tight_caps = caps;
    tight_caps.vram_budget_mb = 2048;
    let step_req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated3x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 3840,
        display_height: 2160,
        base_render_ms: 8.0,
        upscale_ms: 1.0,
        base_vram_mb: 1500,
        upscaler_vram_mb: 256,
        max_latency_cap_ms: 50.0,
        queue_depth: 1,
    };
    let plan = plan_frame_generation(&step_req, &tight_caps).expect("step-down succeeds");
    assert!(plan.vram_within_budget);
    assert!(plan.fallback_applied);
}

#[test]
fn dlss5_guide_scalars_and_showcase_enforce_invariants() {
    assert_eq!(
        validate_dlss5_guide_scalars(5_000, 5_000, true),
        Err(StreamlineBridgeError::SpatialRadiusHalvingForbidden)
    );
    assert_eq!(
        validate_dlss5_guide_scalars(MAX_STYLE_LOCK_BPS + 1, 5_000, false),
        Err(StreamlineBridgeError::StyleLockOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1,
        })
    );
    assert_eq!(
        validate_dlss5_guide_scalars(5_000, MAX_STYLE_LOCK_BPS + 1, false),
        Err(StreamlineBridgeError::MultiBounceOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1,
        })
    );
    assert!(validate_dlss5_guide_scalars(MAX_STYLE_LOCK_BPS, MAX_STYLE_LOCK_BPS, false).is_ok());

    let report = run_upscaler_framegen_showcase();
    assert!(report.capability_matrix_count == UpscalerBackend::ALL.len());
    assert!(report.all_budgets_ok);
}
