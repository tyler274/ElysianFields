#![forbid(unsafe_code)]

use ef_upscaler_framegen_bridge::{
    BackendCapabilities, FrameGenMode, FrameGenRequest, RestirIntegrationMode,
    RestirUpscalerPolicy, UpscalerBackend, UpscalerError, plan_frame_generation,
    resolve_restir_policy, validate_restir_policy,
};

#[test]
fn validate_restir_policy_rejects_contradictory_modes_and_flags() {
    // Every resolved policy across all backends, counts, and opt-ins passes.
    for backend in UpscalerBackend::ALL {
        for lights in [0u32, 63, 64, 128] {
            for opt_in in [false, true] {
                let policy = resolve_restir_policy(backend, lights, opt_in);
                assert!(validate_restir_policy(&policy).is_ok());
            }
        }
    }

    // WasmTemporal with non-DisabledWebGpu mode fails closed even when disabled.
    let bad_webgpu_mode = RestirUpscalerPolicy {
        backend: UpscalerBackend::WasmTemporal,
        mode: RestirIntegrationMode::OptInNonDlssBackend,
        restir_enabled: false,
        dlss_rr_active: false,
        active_light_count: 8,
        many_light_threshold: 64,
    };
    assert!(matches!(
        validate_restir_policy(&bad_webgpu_mode),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));

    // Mismatched dlss_rr_active flag fails closed.
    let bad_flag = RestirUpscalerPolicy {
        backend: UpscalerBackend::Fsr,
        mode: RestirIntegrationMode::OptInNonDlssBackend,
        restir_enabled: false,
        dlss_rr_active: true,
        active_light_count: 8,
        many_light_threshold: 64,
    };
    assert!(matches!(
        validate_restir_policy(&bad_flag),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));

    // OptInManyLight with restir_enabled == false fails closed.
    let bad_many_light = RestirUpscalerPolicy {
        backend: UpscalerBackend::Dlss,
        mode: RestirIntegrationMode::OptInManyLight,
        restir_enabled: false,
        dlss_rr_active: false,
        active_light_count: 96,
        many_light_threshold: 64,
    };
    assert!(matches!(
        validate_restir_policy(&bad_many_light),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));

    // OptInNonDlssBackend paired with DlssRayReconstruction fails closed.
    let bad_non_dlss = RestirUpscalerPolicy {
        backend: UpscalerBackend::DlssRayReconstruction,
        mode: RestirIntegrationMode::OptInNonDlssBackend,
        restir_enabled: false,
        dlss_rr_active: true,
        active_light_count: 4,
        many_light_threshold: 64,
    };
    assert!(matches!(
        validate_restir_policy(&bad_non_dlss),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));
}

#[test]
fn plan_frame_generation_rejects_finite_timing_overflow_to_infinity() {
    let caps = BackendCapabilities::desktop_rtx();
    let req = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated2x,
        upscaler: UpscalerBackend::Dlss,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: f32::MAX,
        upscale_ms: f32::MAX,
        base_vram_mb: 512,
        upscaler_vram_mb: 96,
        max_latency_cap_ms: 35.0,
        queue_depth: 2,
    };
    assert!(matches!(
        plan_frame_generation(&req, &caps),
        Err(UpscalerError::NonFiniteValue(_))
    ));
}
