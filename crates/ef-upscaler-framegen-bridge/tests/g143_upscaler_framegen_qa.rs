#![forbid(unsafe_code)]

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, CapabilityFlags, FrameGenMode, FrameGenRequest, GpuVendor,
    UpscalerBackend, UpscalerError, estimate_framegen_vram_mb, plan_frame_generation,
    run_upscaler_framegen_showcase, run_upscaler_framegen_showcase_json, validate_resolution,
    validate_ui_bypass_strict,
};

fn desktop_caps(vram_budget_mb: u32, flags: CapabilityFlags) -> BackendCapabilities {
    BackendCapabilities {
        target: PlatformRenderTarget::DesktopHardwareRt,
        vendor: GpuVendor::Nvidia,
        flags,
        vram_budget_mb,
        max_ray_depth: 4,
    }
}

#[test]
fn g143_framegen_non_finite_and_resolution_rejections() {
    let caps = desktop_caps(
        16_384,
        CapabilityFlags::from_bits(
            CapabilityFlags::OPTICAL_FLOW.bits()
                | CapabilityFlags::MOTION_VECTORS.bits()
                | CapabilityFlags::UI_BYPASS_LAYER.bits()
                | CapabilityFlags::LOW_LATENCY_REFLEX.bits(),
        ),
    );
    assert!(validate_resolution(0, 1080).is_err());
    assert!(validate_resolution(1920, 0).is_err());
    assert!(validate_resolution(1920, 1080).is_ok());

    for bad_ms in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        let req = FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: UpscalerBackend::Dlss,
            display_width: 1920,
            display_height: 1080,
            base_render_ms: bad_ms,
            upscale_ms: 1.0,
            base_vram_mb: 2_000,
            upscaler_vram_mb: 500,
            max_latency_cap_ms: 35.0,
            queue_depth: 1,
        };
        assert!(matches!(
            plan_frame_generation(&req, &caps),
            Err(UpscalerError::NonFiniteValue(_))
        ));
    }

    let bad_cap_req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated2x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 8.0,
        upscale_ms: 1.0,
        base_vram_mb: 2_000,
        upscaler_vram_mb: 500,
        max_latency_cap_ms: 0.0,
        queue_depth: 1,
    };
    assert!(matches!(
        plan_frame_generation(&bad_cap_req, &caps),
        Err(UpscalerError::NonFiniteValue(_))
    ));
}

#[test]
fn g143_framegen_vram_budget_step_down_and_ui_bypass() {
    let flags = CapabilityFlags::from_bits(
        CapabilityFlags::OPTICAL_FLOW.bits()
            | CapabilityFlags::MOTION_VECTORS.bits()
            | CapabilityFlags::UI_BYPASS_LAYER.bits()
            | CapabilityFlags::LOW_LATENCY_REFLEX.bits(),
    );
    let fg2_vram = estimate_framegen_vram_mb(FrameGenMode::Interpolated2x, 1920, 1080);
    // Budget fits 2x but NOT 3x -> must step down 3x -> 2x.
    let caps = desktop_caps(2_000 + 500 + fg2_vram, flags);
    let req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated3x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 8.0,
        upscale_ms: 1.0,
        base_vram_mb: 2_000,
        upscaler_vram_mb: 500,
        max_latency_cap_ms: 50.0,
        queue_depth: 2,
    };
    let plan = plan_frame_generation(&req, &caps).expect("step down plan");
    assert_eq!(plan.active_mode, FrameGenMode::Interpolated2x);
    assert!(plan.fallback_applied);
    assert!(plan.vram_within_budget);
    assert!(plan.latency_within_cap);
    assert!(validate_ui_bypass_strict(&plan).is_ok());

    let mut bad_ui = plan;
    bad_ui.ui_bypass.post_framegen_composite = false;
    assert!(matches!(
        validate_ui_bypass_strict(&bad_ui),
        Err(UpscalerError::UiBypassViolation(_))
    ));

    // Base + upscaler exceeding VRAM budget fails closed immediately.
    let tiny_caps = desktop_caps(1_000, flags);
    assert!(matches!(
        plan_frame_generation(&req, &tiny_caps),
        Err(UpscalerError::VramBudgetExceeded { .. })
    ));
}

#[test]
fn g143_upscaler_showcase_deterministic_and_ascii() {
    let r1 = run_upscaler_framegen_showcase();
    let r2 = run_upscaler_framegen_showcase();
    assert_eq!(r1, r2);
    let json = run_upscaler_framegen_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}
