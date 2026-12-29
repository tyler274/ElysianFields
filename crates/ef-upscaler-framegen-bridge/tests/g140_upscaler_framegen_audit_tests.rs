#![forbid(unsafe_code)]
//! Regression tests for `ef-upscaler-framegen-bridge` jitter bounds,
//! non-finite float guards, VRAM overflow safety, and fallback coercion.

use ef_neural_render_frontier::ReservoirLayerKind;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget};
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, FrameGenMode, FrameGenRequest, JitterSequence, QualityPreset,
    ReactiveMaskFlags, UpscalerBackend, UpscalerError, build_reactive_mask_directive,
    negotiate_upscaler, plan_frame_generation,
};

#[test]
fn jitter_sequence_sample_for_frame_handles_zero_phase_and_empty_samples() {
    let empty = JitterSequence {
        preset: QualityPreset::Quality,
        phase_count: 0,
        render_to_display_ratio: 1.0,
        samples: Vec::new(),
    };
    let s = empty.sample_for_frame(42);
    assert_eq!(s.phase_index, 0);
    assert_eq!(s.render_offset_px, [0.0, 0.0]);
    assert!(s.render_to_display_ratio.is_finite());

    let seq = ef_upscaler_framegen_bridge::generate_halton_jitter_sequence(
        QualityPreset::Performance,
        1920,
        1080,
        8,
    )
    .expect("valid jitter sequence");
    let mismatched = JitterSequence {
        phase_count: 64,
        samples: seq.samples[..3].to_vec(),
        ..seq
    };
    let wrapped = mismatched.sample_for_frame(5);
    assert_eq!(wrapped.phase_index, 2);
}

#[test]
fn framegen_rejects_non_finite_timings_and_saturates_huge_vram() {
    let caps = BackendCapabilities::desktop_rtx();
    let bad_latency = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated2x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: f32::NAN,
        upscale_ms: 1.0,
        base_vram_mb: 1000,
        upscaler_vram_mb: 100,
        max_latency_cap_ms: 35.0,
        queue_depth: 2,
    };
    assert!(matches!(
        plan_frame_generation(&bad_latency, &caps),
        Err(UpscalerError::NonFiniteValue(_))
    ));

    let overflow_vram = FrameGenRequest {
        base_render_ms: 8.0,
        base_vram_mb: u32::MAX,
        upscaler_vram_mb: 512,
        ..bad_latency
    };
    assert!(matches!(
        plan_frame_generation(&overflow_vram, &caps),
        Err(UpscalerError::VramBudgetExceeded {
            requested_mb: u32::MAX,
            ..
        })
    ));
}

#[test]
fn reactive_mask_rejects_non_finite_coverage_and_webgpu_falls_back_cleanly() {
    assert!(matches!(
        build_reactive_mask_directive(
            Some(HosieryWeaveKind::DiamondFishnet),
            f32::INFINITY,
            1,
            ReservoirLayerKind::Foreground,
            false,
            ReactiveMaskFlags::NONE,
        ),
        Err(UpscalerError::NonFiniteValue(_))
    ));

    let web_caps = BackendCapabilities::webgpu_wasm();
    let neg = negotiate_upscaler(
        UpscalerBackend::DlssRayReconstruction,
        QualityPreset::Quality,
        1920,
        1080,
        &web_caps,
    )
    .expect("fallback should succeed");
    assert!(neg.fallback_applied);
    assert_eq!(neg.selected, UpscalerBackend::WasmTemporal);
    assert!(!neg.restir_default_enabled);

    let bad_target = PlatformRenderTarget::BrowserWebGpuPbr;
    assert_eq!(
        UpscalerBackend::fallback_for_target(bad_target),
        UpscalerBackend::WasmTemporal
    );
}
