//! Integration tests for `ef-upscaler-framegen-bridge`.

use ef_asset_streaming::{
    DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME,
};
use ef_neural_render_frontier::ReservoirLayerKind;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget};
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, CapabilityFlags, FrameGenMode, FrameGenRequest,
    G32_MANY_LIGHT_RESTIR_THRESHOLD, GpuVendor, QualityPreset, ReactiveMaskFlags, ReflexPacingMode,
    RestirIntegrationMode, UpscalerBackend, UpscalerError, UpscalerFramegenReport,
    build_capability_matrix, build_reactive_mask_directive, default_latency_cap_ms,
    estimate_end_to_end_latency_ms, generate_halton_jitter_sequence, halton_value,
    negotiate_upscaler, plan_frame_generation, resolve_restir_policy,
    run_upscaler_framegen_showcase, run_upscaler_framegen_showcase_json, validate_restir_policy,
    validate_ui_bypass_strict,
};
use ef_virtual_geometry::CLUSTER_PAGE_BYTES;

fn desktop_framegen_request(mode: FrameGenMode, base_vram_mb: u32) -> FrameGenRequest {
    FrameGenRequest {
        requested_mode: mode,
        upscaler: UpscalerBackend::DlssRayReconstruction,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 10.5,
        upscale_ms: 1.35,
        base_vram_mb,
        upscaler_vram_mb: 148,
        max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt),
        queue_depth: 2,
    }
}

#[test]
fn all_seven_backends_have_unique_labels_and_consistent_traits() {
    assert_eq!(UpscalerBackend::ALL.len(), 7);
    let mut labels = std::collections::BTreeSet::new();
    for backend in UpscalerBackend::ALL {
        assert!(labels.insert(backend.label()));
        assert!(backend.estimated_overhead_ms_1080p() > 0.0);
        assert!(backend.working_vram_mb(1920, 1080) > 0);
        assert!(backend.working_vram_mb(3840, 2160) >= backend.working_vram_mb(1920, 1080));
    }
    assert!(UpscalerBackend::Dlss.requires_tensor_cores());
    assert!(UpscalerBackend::DlssRayReconstruction.supports_ray_reconstruction());
    assert!(!UpscalerBackend::Native.requires_motion_vectors());
    assert!(UpscalerBackend::WasmTemporal.supports_wasm32());
    assert!(!UpscalerBackend::Dlss.supports_wasm32());
}

#[test]
fn all_five_quality_presets_scale_monotonically_with_valid_dimensions() {
    assert_eq!(QualityPreset::ALL.len(), 5);
    let mut prev_scale = 0.0_f32;
    let mut prev_width = 0_u32;
    for preset in QualityPreset::ALL {
        let scale = preset.render_scale();
        assert!(scale > prev_scale && scale <= 1.0);
        let (rw, rh) = preset
            .compute_render_resolution(1920, 1080)
            .expect("preset resolution must be valid");
        assert!(rw >= prev_width && rw <= 1920);
        assert!((1..=1080).contains(&rh));
        assert!(preset.texture_mip_bias_ev() <= 0.0);
        assert!((8..=128).contains(&preset.recommended_jitter_phase_count()));
        prev_scale = scale;
        prev_width = rw;
    }
    assert_eq!(
        QualityPreset::Dlaa
            .compute_render_resolution(2560, 1440)
            .expect("dlaa resolution"),
        (2560, 1440)
    );
}

#[test]
fn capability_matrix_covers_all_seven_backends_across_vendors() {
    let rtx = BackendCapabilities::desktop_rtx();
    let matrix = build_capability_matrix(&rtx, 1920, 1080).expect("rtx matrix");
    assert_eq!(matrix.len(), 7);
    let supported = |b: UpscalerBackend| {
        matrix
            .iter()
            .find(|e| e.backend == b)
            .expect("entry exists")
            .supported
    };
    assert!(supported(UpscalerBackend::Native));
    assert!(supported(UpscalerBackend::Dlss));
    assert!(supported(UpscalerBackend::DlssRayReconstruction));
    assert!(supported(UpscalerBackend::Xess));
    assert!(supported(UpscalerBackend::Fsr));
    assert!(!supported(UpscalerBackend::MetalFx));
    assert!(supported(UpscalerBackend::WasmTemporal));

    let apple_caps = BackendCapabilities {
        target: PlatformRenderTarget::DesktopHardwareRt,
        vendor: GpuVendor::Apple,
        flags: CapabilityFlags::METAL_FX
            .union(CapabilityFlags::COMPUTE_SHADERS)
            .union(CapabilityFlags::MOTION_VECTORS),
        vram_budget_mb: 8192,
        max_ray_depth: 2,
    };
    let apple_neg = negotiate_upscaler(
        UpscalerBackend::MetalFx,
        QualityPreset::Quality,
        1920,
        1080,
        &apple_caps,
    )
    .expect("apple metal_fx negotiation");
    assert_eq!(apple_neg.selected, UpscalerBackend::MetalFx);
    assert!(!apple_neg.fallback_applied);
}

#[test]
fn negotiation_fails_closed_to_native_and_wasm_temporal() {
    let mobile = BackendCapabilities::mobile_hybrid();
    let neg_dlss = negotiate_upscaler(
        UpscalerBackend::DlssRayReconstruction,
        QualityPreset::Quality,
        1280,
        720,
        &mobile,
    )
    .expect("mobile fallback");
    assert_eq!(neg_dlss.selected, UpscalerBackend::Native);
    assert!(neg_dlss.fallback_applied);
    assert_eq!(neg_dlss.preset, QualityPreset::Dlaa);
    assert!(neg_dlss.fallback_reason.is_some());

    let webgpu = BackendCapabilities::webgpu_wasm();
    let neg_xess = negotiate_upscaler(
        UpscalerBackend::Xess,
        QualityPreset::Performance,
        1280,
        720,
        &webgpu,
    )
    .expect("webgpu fallback");
    assert_eq!(neg_xess.selected, UpscalerBackend::WasmTemporal);
    assert!(neg_xess.fallback_applied);
    assert_eq!(neg_xess.preset, QualityPreset::Performance);
}

#[test]
fn negotiation_rejects_impossible_vram_budget_and_bad_resolutions() {
    let tiny_vram = BackendCapabilities {
        vram_budget_mb: 4,
        ..BackendCapabilities::desktop_rtx()
    };
    assert!(matches!(
        negotiate_upscaler(
            UpscalerBackend::Dlss,
            QualityPreset::Quality,
            1920,
            1080,
            &tiny_vram,
        ),
        Err(UpscalerError::VramBudgetExceeded { limit_mb: 4, .. })
    ));

    assert!(matches!(
        negotiate_upscaler(
            UpscalerBackend::Native,
            QualityPreset::Dlaa,
            0,
            1080,
            &BackendCapabilities::desktop_rtx(),
        ),
        Err(UpscalerError::InvalidResolution {
            width: 0,
            height: 1080
        })
    ));
}

#[test]
fn halton_radical_inverse_matches_known_values() {
    assert_eq!(halton_value(0, 2), 0.0);
    assert!((halton_value(1, 2) - 0.5).abs() < 1e-6);
    assert!((halton_value(2, 2) - 0.25).abs() < 1e-6);
    assert!((halton_value(3, 2) - 0.75).abs() < 1e-6);
    assert!((halton_value(1, 3) - (1.0 / 3.0)).abs() < 1e-6);
    assert!((halton_value(2, 3) - (2.0 / 3.0)).abs() < 1e-6);
    assert!((halton_value(3, 3) - (1.0 / 9.0)).abs() < 1e-6);
}

#[test]
fn halton_jitter_sequence_is_bounded_scaled_and_cyclic() {
    let seq_perf = generate_halton_jitter_sequence(QualityPreset::Performance, 1920, 1080, 32)
        .expect("perf jitter");
    let seq_dlaa =
        generate_halton_jitter_sequence(QualityPreset::Dlaa, 1920, 1080, 32).expect("dlaa jitter");

    assert_eq!(seq_perf.phase_count, 32);
    assert!((seq_perf.render_to_display_ratio - 0.5).abs() < 1e-5);
    assert!((seq_dlaa.render_to_display_ratio - 1.0).abs() < 1e-5);

    for s in &seq_perf.samples {
        for axis in 0..2 {
            assert!(s.render_offset_px[axis].is_finite());
            assert!((-0.5..=0.5).contains(&s.render_offset_px[axis]));
            assert!(s.scaled_offset_px[axis].abs() <= 0.25 + 1e-5);
        }
    }
    assert_eq!(seq_perf.sample_for_frame(0), seq_perf.sample_for_frame(32));
    assert_eq!(seq_perf.sample_for_frame(5), seq_perf.sample_for_frame(37));

    assert!(matches!(
        generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 0),
        Err(UpscalerError::InvalidJitterPhaseCount { count: 0 })
    ));
}

#[test]
fn reactive_mask_sets_hosiery_fishnet_and_lace_protection_flags() {
    let fishnet_far = build_reactive_mask_directive(
        Some(HosieryWeaveKind::DiamondFishnet),
        2.5,
        2,
        ReservoirLayerKind::Foreground,
        false,
        ReactiveMaskFlags::NONE,
    )
    .expect("fishnet mask");
    assert!(fishnet_far.flags.has_hosiery_protection());
    assert!(
        fishnet_far
            .flags
            .contains(ReactiveMaskFlags::FISHNET_OPEN_LATTICE)
    );
    assert!(
        fishnet_far
            .flags
            .contains(ReactiveMaskFlags::ALPHA_TRANSPARENCY)
    );
    assert!(fishnet_far.force_history_clamp);
    assert!(fishnet_far.hosiery_mip_bias_ev > 0.0);

    let fishnet_near = build_reactive_mask_directive(
        Some(HosieryWeaveKind::DiamondFishnet),
        12.0,
        1,
        ReservoirLayerKind::Foreground,
        false,
        ReactiveMaskFlags::NONE,
    )
    .expect("near fishnet mask");
    assert!(fishnet_far.reactive_weight > fishnet_near.reactive_weight);

    let lace = build_reactive_mask_directive(
        Some(HosieryWeaveKind::LaceTrim),
        3.0,
        2,
        ReservoirLayerKind::Midground,
        true,
        ReactiveMaskFlags::SUBPIXEL_HAIR_STRAND,
    )
    .expect("lace mask");
    assert!(lace.flags.contains(ReactiveMaskFlags::LACE_TRIM_EDGE));
    assert!(lace.flags.contains(ReactiveMaskFlags::DISOCCLUDED_HISTORY));
    assert!(lace.reactive_weight >= 0.92);
}

#[test]
fn reactive_mask_rejects_non_finite_or_zero_coverage() {
    assert!(
        build_reactive_mask_directive(
            Some(HosieryWeaveKind::SheerNylonDenier20),
            f32::NAN,
            1,
            ReservoirLayerKind::Foreground,
            false,
            ReactiveMaskFlags::NONE,
        )
        .is_err()
    );
    assert!(
        build_reactive_mask_directive(
            None,
            0.0,
            1,
            ReservoirLayerKind::Background,
            false,
            ReactiveMaskFlags::NONE,
        )
        .is_err()
    );
}

#[test]
fn g32_solari_restir_defaults_off_under_dlss_rr_and_opts_in_at_threshold() {
    let default_rr = resolve_restir_policy(UpscalerBackend::DlssRayReconstruction, 16, false);
    assert_eq!(default_rr.mode, RestirIntegrationMode::OffWithDlssRr);
    assert!(!default_rr.restir_enabled);
    assert!(default_rr.dlss_rr_active);
    assert!(validate_restir_policy(&default_rr).is_ok());

    let many_lights = resolve_restir_policy(
        UpscalerBackend::DlssRayReconstruction,
        G32_MANY_LIGHT_RESTIR_THRESHOLD,
        false,
    );
    assert_eq!(many_lights.mode, RestirIntegrationMode::OptInManyLight);
    assert!(many_lights.restir_enabled);
    assert!(validate_restir_policy(&many_lights).is_ok());

    let explicit_opt_in = resolve_restir_policy(UpscalerBackend::DlssRayReconstruction, 4, true);
    assert!(explicit_opt_in.restir_enabled);
    assert!(validate_restir_policy(&explicit_opt_in).is_ok());

    let webgpu = resolve_restir_policy(UpscalerBackend::WasmTemporal, 256, true);
    assert_eq!(webgpu.mode, RestirIntegrationMode::DisabledWebGpu);
    assert!(!webgpu.restir_enabled);
    assert!(validate_restir_policy(&webgpu).is_ok());
}

#[test]
fn restir_policy_validator_rejects_contradictory_states() {
    let mut bad_rr = resolve_restir_policy(UpscalerBackend::DlssRayReconstruction, 8, false);
    bad_rr.restir_enabled = true;
    assert!(matches!(
        validate_restir_policy(&bad_rr),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));

    let mut bad_wasm = resolve_restir_policy(UpscalerBackend::WasmTemporal, 8, false);
    bad_wasm.restir_enabled = true;
    assert!(matches!(
        validate_restir_policy(&bad_wasm),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));
}

#[test]
fn framegen_passes_on_desktop_rtx_with_ui_bypass_and_reflex_clamping() {
    let caps = BackendCapabilities::desktop_rtx();
    let req = desktop_framegen_request(FrameGenMode::Interpolated2x, 512);
    let plan = plan_frame_generation(&req, &caps).expect("desktop framegen");

    assert_eq!(plan.active_mode, FrameGenMode::Interpolated2x);
    assert!(!plan.fallback_applied);
    assert!(plan.input_requirements.satisfied);
    assert!(plan.ui_bypass.excluded_from_interpolation);
    assert!(plan.ui_bypass.post_framegen_composite);
    assert_eq!(
        plan.ui_bypass.hud_pass_id,
        "tactical_clarity_overlay_composite"
    );
    assert!(validate_ui_bypass_strict(&plan).is_ok());
    assert_eq!(plan.reflex_pacing, ReflexPacingMode::Active);
    assert!(plan.latency_within_cap);
    assert!(plan.vram_within_budget);
    assert_eq!(
        plan.streaming_upload_bytes_per_frame,
        DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
    );
    assert_eq!(plan.virtual_geometry_page_bytes, CLUSTER_PAGE_BYTES);
    assert!(plan.effective_output_fps >= 60);
}

#[test]
fn framegen_disables_when_optical_flow_or_ui_bypass_missing() {
    let no_flow = BackendCapabilities {
        flags: CapabilityFlags::MOTION_VECTORS.union(CapabilityFlags::UI_BYPASS_LAYER),
        ..BackendCapabilities::desktop_rtx()
    };
    let req = desktop_framegen_request(FrameGenMode::Interpolated2x, 512);
    let plan_no_flow = plan_frame_generation(&req, &no_flow).expect("missing optical flow");
    assert_eq!(plan_no_flow.active_mode, FrameGenMode::Disabled);
    assert!(plan_no_flow.fallback_applied);
    assert!(
        plan_no_flow
            .input_requirements
            .missing_requirements
            .contains(&"optical_flow".to_owned())
    );

    let no_ui_bypass = BackendCapabilities {
        flags: CapabilityFlags::MOTION_VECTORS.union(CapabilityFlags::OPTICAL_FLOW),
        ..BackendCapabilities::desktop_rtx()
    };
    let plan_no_bypass = plan_frame_generation(&req, &no_ui_bypass).expect("missing ui bypass");
    assert_eq!(plan_no_bypass.active_mode, FrameGenMode::Disabled);
    assert!(
        plan_no_bypass
            .input_requirements
            .missing_requirements
            .contains(&"ui_bypass_layer".to_owned())
    );
}

#[test]
fn framegen_enforces_vram_cap_by_stepping_down_and_failing_closed() {
    let caps = BackendCapabilities {
        vram_budget_mb: 1000,
        ..BackendCapabilities::desktop_rtx()
    };
    // base(600) + upscaler(148) = 748; 3x needs +290 (=1038 > 1000), 2x needs +180 (=928 <= 1000).
    let req_step_down = desktop_framegen_request(FrameGenMode::Interpolated3x, 600);
    let plan = plan_frame_generation(&req_step_down, &caps).expect("step down 3x -> 2x");
    assert_eq!(plan.active_mode, FrameGenMode::Interpolated2x);
    assert!(plan.fallback_applied);
    assert!(plan.vram_used_mb <= 1000);
    assert!(plan.vram_within_budget);

    // Base + upscaler alone exceed 1000 -> hard error.
    let req_overflow = desktop_framegen_request(FrameGenMode::Interpolated2x, 900);
    assert!(matches!(
        plan_frame_generation(&req_overflow, &caps),
        Err(UpscalerError::VramBudgetExceeded { limit_mb: 1000, .. })
    ));
}

#[test]
fn framegen_enforces_reflex_latency_cap_by_stepping_down() {
    let caps = BackendCapabilities::desktop_rtx();
    // Without Reflex, queue depth 3 adds substantial latency.
    let no_reflex_lat = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated3x,
        11.0,
        1.35,
        1920,
        1080,
        3,
        false,
    );
    let reflex_lat = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated3x,
        11.0,
        1.35,
        1920,
        1080,
        3,
        true,
    );
    assert!(reflex_lat < no_reflex_lat);

    let mut tight_req = desktop_framegen_request(FrameGenMode::Interpolated3x, 512);
    tight_req.max_latency_cap_ms = 20.0;
    let plan = plan_frame_generation(&tight_req, &caps).expect("latency step down");
    assert_ne!(plan.active_mode, FrameGenMode::Interpolated3x);
    assert!(plan.fallback_applied);
    assert!(plan.latency_within_cap);
}

#[test]
fn framegen_rejects_non_finite_timings_and_unpaired_upscalers() {
    let caps = BackendCapabilities::desktop_rtx();
    let mut bad_req = desktop_framegen_request(FrameGenMode::Interpolated2x, 512);
    bad_req.base_render_ms = f32::NAN;
    assert!(plan_frame_generation(&bad_req, &caps).is_err());

    let mut native_req = desktop_framegen_request(FrameGenMode::Interpolated2x, 512);
    native_req.upscaler = UpscalerBackend::Native;
    let plan = plan_frame_generation(&native_req, &caps).expect("native unpaired");
    assert_eq!(plan.active_mode, FrameGenMode::Disabled);
    assert!(plan.fallback_applied);
}

#[test]
fn strict_ui_bypass_validator_rejects_interpolated_hud() {
    let caps = BackendCapabilities::desktop_rtx();
    let req = desktop_framegen_request(FrameGenMode::Interpolated2x, 512);
    let mut plan = plan_frame_generation(&req, &caps).expect("desktop framegen");
    plan.ui_bypass.excluded_from_interpolation = false;
    assert!(matches!(
        validate_ui_bypass_strict(&plan),
        Err(UpscalerError::UiBypassViolation(_))
    ));
}

#[test]
fn showcase_is_deterministic_bridges_all_four_crates_and_json_roundtrips() {
    let first = run_upscaler_framegen_showcase();
    let second = run_upscaler_framegen_showcase();
    assert_eq!(first, second);
    assert!(first.all_budgets_ok);
    assert_eq!(first.capability_matrix_count, 7);
    assert_eq!(
        first.desktop_negotiation.selected,
        UpscalerBackend::DlssRayReconstruction
    );
    assert_eq!(first.mobile_negotiation.selected, UpscalerBackend::Native);
    assert_eq!(
        first.webgpu_negotiation.selected,
        UpscalerBackend::WasmTemporal
    );
    assert!(!first.dlss_rr_restir_policy.restir_enabled);
    assert_eq!(first.viewport_pass_count_desktop, 10);
    assert_eq!(first.neural_dvsm_kv_cache_bytes, 0);
    assert_eq!(first.virtual_geometry_page_bytes, CLUSTER_PAGE_BYTES);
    assert!(first.virtual_geometry_visible_clusters > 0);
    assert_eq!(
        first.streaming_desktop_upload_bytes,
        DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
    );
    assert_eq!(
        first.streaming_mobile_upload_bytes,
        MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
    );
    assert_ne!(first.report_digest, 0);

    let json = run_upscaler_framegen_showcase_json().expect("showcase json");
    let decoded: UpscalerFramegenReport = serde_json::from_str(&json).expect("decode json");
    assert_eq!(first, decoded);
}
