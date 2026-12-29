//! G140 QA verification suite for `ef-upscaler-framegen-bridge`.
//!
//! Covers backend selection/fallback invariants, resolution and VRAM clamping,
//! Halton jitter and reactive mask bounds, frame-generation latency/UI-bypass
//! enforcement, Streamline guide/constants boundary validation, and showcase
//! digest determinism.

#![forbid(unsafe_code)]

use ef_neural_render_frontier::ReservoirLayerKind;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget};
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, CapabilityFlags, Dlss5NeuralGuideConfig, FrameGenMode, FrameGenRequest,
    GpuVendor, MAX_DIMENSION_PX, MAX_JITTER_PHASE_COUNT, MAX_STYLE_LOCK_BPS, QualityPreset,
    ReactiveMaskFlags, ReflexPacingMode, RestirIntegrationMode, RestirUpscalerPolicy,
    StreamlineBridgeError, StreamlineCommonConstants, UpscalerBackend, UpscalerError,
    UpscalerFramegenReport, build_capability_matrix, build_reactive_mask_directive,
    default_latency_cap_ms, estimate_end_to_end_latency_ms, estimate_framegen_overhead_ms,
    estimate_framegen_vram_mb, generate_halton_jitter_sequence, negotiate_upscaler,
    plan_frame_generation, resolve_restir_policy, run_upscaler_framegen_showcase,
    run_upscaler_framegen_showcase_json, validate_common_constants, validate_dlss5_guide_config,
    validate_resolution, validate_restir_policy, validate_ui_bypass_strict,
};

fn base_framegen_request(mode: FrameGenMode) -> FrameGenRequest {
    FrameGenRequest {
        requested_mode: mode,
        upscaler: UpscalerBackend::DlssRayReconstruction,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 9.0,
        upscale_ms: 1.35,
        base_vram_mb: 512,
        upscaler_vram_mb: 148,
        max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt),
        queue_depth: 3,
    }
}

fn valid_streamline_constants() -> StreamlineCommonConstants {
    let id = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    StreamlineCommonConstants {
        camera_view_to_clip: id,
        clip_to_camera_view: id,
        clip_to_prev_clip: id,
        viewport_width: 1920,
        viewport_height: 1080,
        jitter_offset: [0.0, 0.0],
        mvec_scale: [1.0, 1.0],
        camera_near: 0.1,
        camera_far: 1000.0,
        camera_fov: core::f32::consts::FRAC_PI_3,
        camera_aspect_ratio: 16.0 / 9.0,
        depth_inverted: true,
        reset: false,
        frame_index: 0,
    }
}

#[test]
fn qa_backend_selection_fallback_and_vram_clamping() {
    assert!(validate_resolution(1, 1).is_ok());
    assert!(validate_resolution(MAX_DIMENSION_PX, MAX_DIMENSION_PX).is_ok());
    assert_eq!(
        validate_resolution(0, 1),
        Err(UpscalerError::InvalidResolution {
            width: 0,
            height: 1
        })
    );
    assert_eq!(
        validate_resolution(1, 0),
        Err(UpscalerError::InvalidResolution {
            width: 1,
            height: 0
        })
    );
    assert_eq!(
        validate_resolution(MAX_DIMENSION_PX + 1, 1080),
        Err(UpscalerError::InvalidResolution {
            width: MAX_DIMENSION_PX + 1,
            height: 1080,
        })
    );
    assert_eq!(
        validate_resolution(1920, MAX_DIMENSION_PX + 1),
        Err(UpscalerError::InvalidResolution {
            width: 1920,
            height: MAX_DIMENSION_PX + 1,
        })
    );

    // Working VRAM stays clamped to a positive floor at 1x1 and scales monotonically.
    for backend in UpscalerBackend::ALL {
        let tiny = backend.working_vram_mb(1, 1);
        let hd = backend.working_vram_mb(1280, 720);
        let fhd = backend.working_vram_mb(1920, 1080);
        let uhd = backend.working_vram_mb(3840, 2160);
        assert!(tiny > 0);
        assert!(tiny <= hd);
        assert!(hd <= fhd);
        assert!(fhd <= uhd);
    }

    // WebGPU host missing compute shaders falls all the way back from WasmTemporal to Native/Dlaa.
    let webgpu_no_compute = BackendCapabilities {
        flags: CapabilityFlags::MOTION_VECTORS,
        ..BackendCapabilities::webgpu_wasm()
    };
    let webgpu_fb = negotiate_upscaler(
        UpscalerBackend::WasmTemporal,
        QualityPreset::Performance,
        1280,
        720,
        &webgpu_no_compute,
    )
    .expect("double fallback to native must succeed");
    assert_eq!(webgpu_fb.selected, UpscalerBackend::Native);
    assert_eq!(webgpu_fb.preset, QualityPreset::Dlaa);
    assert!(webgpu_fb.fallback_applied);
    assert!(!webgpu_fb.restir_default_enabled);

    // NVIDIA without RAY_RECONSTRUCTION permits Dlss but falls back on DlssRayReconstruction.
    let rtx_no_rr = BackendCapabilities {
        flags: CapabilityFlags::TENSOR_CORES
            .union(CapabilityFlags::COMPUTE_SHADERS)
            .union(CapabilityFlags::MOTION_VECTORS),
        ..BackendCapabilities::desktop_rtx()
    };
    let dlss_ok = negotiate_upscaler(
        UpscalerBackend::Dlss,
        QualityPreset::Quality,
        1920,
        1080,
        &rtx_no_rr,
    )
    .expect("dlss without rr");
    assert_eq!(dlss_ok.selected, UpscalerBackend::Dlss);
    assert!(!dlss_ok.fallback_applied);
    assert!(!dlss_ok.restir_default_enabled);

    let rr_fb = negotiate_upscaler(
        UpscalerBackend::DlssRayReconstruction,
        QualityPreset::Quality,
        1920,
        1080,
        &rtx_no_rr,
    )
    .expect("dlss-rr fallback");
    assert_eq!(rr_fb.selected, UpscalerBackend::Native);
    assert!(rr_fb.fallback_applied);

    // NVIDIA without TENSOR_CORES rejects Dlss and falls back.
    let nvidia_no_tensor = BackendCapabilities {
        flags: CapabilityFlags::COMPUTE_SHADERS.union(CapabilityFlags::MOTION_VECTORS),
        ..BackendCapabilities::desktop_rtx()
    };
    let no_tensor_fb = negotiate_upscaler(
        UpscalerBackend::Dlss,
        QualityPreset::Balanced,
        1920,
        1080,
        &nvidia_no_tensor,
    )
    .expect("nvidia no-tensor fallback");
    assert_eq!(no_tensor_fb.selected, UpscalerBackend::Native);
    assert!(no_tensor_fb.fallback_applied);

    // Apple host missing METAL_FX flag falls back cleanly.
    let apple_no_flag = BackendCapabilities {
        vendor: GpuVendor::Apple,
        flags: CapabilityFlags::COMPUTE_SHADERS.union(CapabilityFlags::MOTION_VECTORS),
        ..BackendCapabilities::desktop_rtx()
    };
    let apple_fb = negotiate_upscaler(
        UpscalerBackend::MetalFx,
        QualityPreset::Quality,
        1920,
        1080,
        &apple_no_flag,
    )
    .expect("apple no-flag fallback");
    assert_eq!(apple_fb.selected, UpscalerBackend::Native);
    assert!(apple_fb.fallback_applied);

    // Exact VRAM boundary succeeds; 1 MiB below triggers fallback to Native.
    let exact_vram = UpscalerBackend::Fsr.working_vram_mb(1920, 1080);
    let at_cap = BackendCapabilities {
        vram_budget_mb: exact_vram,
        ..BackendCapabilities::desktop_rtx()
    };
    let fsr_exact = negotiate_upscaler(
        UpscalerBackend::Fsr,
        QualityPreset::Quality,
        1920,
        1080,
        &at_cap,
    )
    .expect("exact vram budget");
    assert_eq!(fsr_exact.selected, UpscalerBackend::Fsr);
    assert!(!fsr_exact.fallback_applied);

    let below_cap = BackendCapabilities {
        vram_budget_mb: exact_vram - 1,
        ..BackendCapabilities::desktop_rtx()
    };
    let fsr_fb = negotiate_upscaler(
        UpscalerBackend::Fsr,
        QualityPreset::Quality,
        1920,
        1080,
        &below_cap,
    )
    .expect("below vram budget fallback");
    assert_eq!(fsr_fb.selected, UpscalerBackend::Native);
    assert!(fsr_fb.fallback_applied);

    // Capability matrix matches check_backend_support across all 3 host profiles.
    for caps in [
        BackendCapabilities::desktop_rtx(),
        BackendCapabilities::mobile_hybrid(),
        BackendCapabilities::webgpu_wasm(),
    ] {
        let matrix = build_capability_matrix(&caps, 1920, 1080).expect("matrix");
        assert_eq!(matrix.len(), UpscalerBackend::ALL.len());
        let expected_fallback = UpscalerBackend::fallback_for_target(caps.target);
        for entry in matrix {
            let check = caps.check_backend_support(entry.backend, 1920, 1080);
            assert_eq!(entry.supported, check.is_ok());
            assert_eq!(entry.reason.is_some(), check.is_err());
            assert_eq!(entry.fallback_if_unsupported, expected_fallback);
            assert_eq!(
                entry.working_vram_mb,
                entry.backend.working_vram_mb(1920, 1080)
            );
        }
    }
    assert!(matches!(
        build_capability_matrix(
            &BackendCapabilities::desktop_rtx(),
            MAX_DIMENSION_PX + 1,
            1080
        ),
        Err(UpscalerError::InvalidResolution { .. })
    ));
}

#[test]
fn qa_scale_ratio_jitter_phase_and_reactive_mask_bounds() {
    // Render resolution clamps inside [1, display] even at extreme dimensions.
    for preset in QualityPreset::ALL {
        assert_eq!(
            preset
                .compute_render_resolution(1, 1)
                .expect("1x1 preset clamp"),
            (1, 1)
        );
        let (max_w, max_h) = preset
            .compute_render_resolution(MAX_DIMENSION_PX, MAX_DIMENSION_PX)
            .expect("max preset clamp");
        assert!((1..=MAX_DIMENSION_PX).contains(&max_w));
        assert!((1..=MAX_DIMENSION_PX).contains(&max_h));
        assert!(preset.texture_mip_bias_ev().is_finite());
        assert!(preset.texture_mip_bias_ev() <= 0.0);
        assert!((8..=128).contains(&preset.recommended_jitter_phase_count()));

        let seq = generate_halton_jitter_sequence(preset, 1920, 1080, MAX_JITTER_PHASE_COUNT)
            .expect("max phase jitter sequence");
        assert_eq!(seq.samples.len(), MAX_JITTER_PHASE_COUNT as usize);
        assert!(seq.render_to_display_ratio >= 0.1 && seq.render_to_display_ratio <= 1.0);
        for sample in &seq.samples {
            for axis in 0..2 {
                assert!(sample.render_offset_px[axis].is_finite());
                assert!((-0.5..=0.5).contains(&sample.render_offset_px[axis]));
                assert!(
                    sample.scaled_offset_px[axis].abs() <= 0.5 * seq.render_to_display_ratio + 1e-5
                );
            }
        }
        assert_eq!(
            seq.sample_for_frame(7),
            seq.sample_for_frame(7 + u64::from(MAX_JITTER_PHASE_COUNT))
        );
    }

    assert_eq!(
        generate_halton_jitter_sequence(QualityPreset::Dlaa, 1920, 1080, 1)
            .expect("single phase")
            .samples
            .len(),
        1
    );
    assert_eq!(
        generate_halton_jitter_sequence(
            QualityPreset::Quality,
            1920,
            1080,
            MAX_JITTER_PHASE_COUNT + 1,
        ),
        Err(UpscalerError::InvalidJitterPhaseCount {
            count: MAX_JITTER_PHASE_COUNT + 1,
        })
    );

    // Reactive mask rejects non-finite or non-positive coverage.
    for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 0.0, -1.5] {
        assert!(matches!(
            build_reactive_mask_directive(
                None,
                bad,
                1,
                ReservoirLayerKind::Foreground,
                false,
                ReactiveMaskFlags::NONE,
            ),
            Err(UpscalerError::NonFiniteValue(_))
        ));
    }

    // All hosiery weave kinds preserve bounded weights and non-negative mip bias.
    for weave in [
        HosieryWeaveKind::SheerNylonDenier20,
        HosieryWeaveKind::OpaqueMicrofiber,
        HosieryWeaveKind::DiamondFishnet,
        HosieryWeaveKind::LaceTrim,
    ] {
        let dir = build_reactive_mask_directive(
            Some(weave),
            1.5,
            2,
            ReservoirLayerKind::Background,
            false,
            ReactiveMaskFlags::VFX_ADDITIVE,
        )
        .expect("weave directive");
        assert!(dir.flags.has_hosiery_protection());
        assert!(dir.flags.contains(ReactiveMaskFlags::ALPHA_TRANSPARENCY));
        assert!(dir.force_history_clamp);
        assert!((0.0..=1.0).contains(&dir.reactive_weight));
        assert!((0.0..=1.0).contains(&dir.transparency_composition));
        assert!(dir.reactive_weight >= 0.75);
        assert!(dir.transparency_composition >= 0.80);
        assert!(dir.hosiery_mip_bias_ev >= 0.0);
        assert_eq!(dir.hosiery_weave, Some(weave));
    }
}

#[test]
fn qa_framegen_latency_vram_bounds_and_ui_bypass_contract() {
    assert_eq!(
        estimate_framegen_vram_mb(FrameGenMode::Disabled, 1920, 1080),
        0
    );
    assert_eq!(
        estimate_framegen_overhead_ms(FrameGenMode::Disabled, 1920, 1080),
        0.0
    );
    assert_eq!(
        estimate_framegen_vram_mb(FrameGenMode::Interpolated2x, 1, 1),
        90
    );
    assert_eq!(
        estimate_framegen_vram_mb(FrameGenMode::Interpolated3x, 1, 1),
        145
    );
    assert!(
        estimate_framegen_vram_mb(FrameGenMode::Interpolated3x, 3840, 2160)
            > estimate_framegen_vram_mb(FrameGenMode::Interpolated2x, 3840, 2160)
    );
    assert!(
        estimate_framegen_overhead_ms(FrameGenMode::Interpolated3x, 1920, 1080)
            > estimate_framegen_overhead_ms(FrameGenMode::Interpolated2x, 1920, 1080)
    );

    assert!(
        default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt)
            < default_latency_cap_ms(PlatformRenderTarget::MobileHybridRt)
    );
    assert!(
        default_latency_cap_ms(PlatformRenderTarget::MobileHybridRt)
            < default_latency_cap_ms(PlatformRenderTarget::BrowserWebGpuPbr)
    );

    // Reflex clamps queue depth to exactly 1; non-Reflex floors queue depth at 1.
    let reflex_q0 = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        10.0,
        1.0,
        1920,
        1080,
        0,
        true,
    );
    let reflex_q1 = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        10.0,
        1.0,
        1920,
        1080,
        1,
        true,
    );
    let reflex_q4 = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        10.0,
        1.0,
        1920,
        1080,
        4,
        true,
    );
    assert!((reflex_q0 - reflex_q1).abs() < 1e-5);
    assert!((reflex_q1 - reflex_q4).abs() < 1e-5);

    let std_q0 = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        10.0,
        1.0,
        1920,
        1080,
        0,
        false,
    );
    let std_q1 = estimate_end_to_end_latency_ms(
        FrameGenMode::Interpolated2x,
        10.0,
        1.0,
        1920,
        1080,
        1,
        false,
    );
    assert!((std_q0 - std_q1).abs() < 1e-5);

    let caps = BackendCapabilities::desktop_rtx();

    // Non-finite or negative timings and invalid latency caps are rejected.
    for bad_ms in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1] {
        let mut req = base_framegen_request(FrameGenMode::Interpolated2x);
        req.base_render_ms = bad_ms;
        assert!(matches!(
            plan_frame_generation(&req, &caps),
            Err(UpscalerError::NonFiniteValue(_))
        ));

        let mut req_up = base_framegen_request(FrameGenMode::Interpolated2x);
        req_up.upscale_ms = bad_ms;
        assert!(matches!(
            plan_frame_generation(&req_up, &caps),
            Err(UpscalerError::NonFiniteValue(_))
        ));
    }
    for bad_cap in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let mut req = base_framegen_request(FrameGenMode::Interpolated2x);
        req.max_latency_cap_ms = bad_cap;
        assert!(matches!(
            plan_frame_generation(&req, &caps),
            Err(UpscalerError::NonFiniteValue(_))
        ));
    }

    // Ultra-tight latency cap forces complete step-down 3x -> 2x -> Disabled.
    let mut ultra_tight = base_framegen_request(FrameGenMode::Interpolated3x);
    ultra_tight.max_latency_cap_ms = 5.0;
    let disabled_plan = plan_frame_generation(&ultra_tight, &caps).expect("step down to disabled");
    assert_eq!(disabled_plan.active_mode, FrameGenMode::Disabled);
    assert!(disabled_plan.fallback_applied);
    assert!(!disabled_plan.latency_within_cap);

    // Without LOW_LATENCY_REFLEX, queue_depth is not clamped to 1 and mode reports Standard.
    let no_reflex_caps = BackendCapabilities {
        flags: CapabilityFlags::OPTICAL_FLOW
            .union(CapabilityFlags::MOTION_VECTORS)
            .union(CapabilityFlags::UI_BYPASS_LAYER),
        ..BackendCapabilities::desktop_rtx()
    };
    let std_plan = plan_frame_generation(
        &base_framegen_request(FrameGenMode::Interpolated2x),
        &no_reflex_caps,
    )
    .expect("standard pacing");
    assert_eq!(std_plan.reflex_pacing, ReflexPacingMode::Standard);

    // Strict UI bypass rejects either violated boolean when active, permits Disabled.
    let mut active_plan =
        plan_frame_generation(&base_framegen_request(FrameGenMode::Interpolated2x), &caps)
            .expect("active plan");
    assert!(validate_ui_bypass_strict(&active_plan).is_ok());

    active_plan.ui_bypass.post_framegen_composite = false;
    assert!(matches!(
        validate_ui_bypass_strict(&active_plan),
        Err(UpscalerError::UiBypassViolation(_))
    ));

    active_plan.active_mode = FrameGenMode::Disabled;
    active_plan.ui_bypass.excluded_from_interpolation = false;
    assert!(validate_ui_bypass_strict(&active_plan).is_ok());

    // Missing motion vectors disables framegen cleanly.
    let no_mvec_caps = BackendCapabilities {
        flags: CapabilityFlags::OPTICAL_FLOW.union(CapabilityFlags::UI_BYPASS_LAYER),
        ..BackendCapabilities::desktop_rtx()
    };
    let no_mvec_plan = plan_frame_generation(
        &base_framegen_request(FrameGenMode::Interpolated2x),
        &no_mvec_caps,
    )
    .expect("missing mvec");
    assert_eq!(no_mvec_plan.active_mode, FrameGenMode::Disabled);
    assert!(
        no_mvec_plan
            .input_requirements
            .missing_requirements
            .contains(&"motion_vectors".to_owned())
    );
}

#[test]
fn qa_streamline_constants_restir_and_showcase_digest_determinism() {
    let first = run_upscaler_framegen_showcase();
    let second = run_upscaler_framegen_showcase();
    assert_eq!(first, second);
    assert_eq!(first.report_digest, second.report_digest);
    assert_ne!(first.report_digest, 0);
    assert!(first.all_budgets_ok);
    assert_eq!(
        first.desktop_jitter_phases,
        first.desktop_negotiation.jitter_phase_count
    );

    let json_a = run_upscaler_framegen_showcase_json().expect("json a");
    let json_b = run_upscaler_framegen_showcase_json().expect("json b");
    assert_eq!(json_a, json_b);
    let roundtrip: UpscalerFramegenReport = serde_json::from_str(&json_a).expect("roundtrip");
    assert_eq!(roundtrip, first);
    assert_eq!(roundtrip.report_digest, first.report_digest);

    // Streamline common constants reject zero viewport, non-finite values, and invalid projection.
    let ok = valid_streamline_constants();
    assert!(validate_common_constants(&ok).is_ok());

    let mut zero_vp = ok;
    zero_vp.viewport_width = 0;
    assert_eq!(
        validate_common_constants(&zero_vp),
        Err(StreamlineBridgeError::ZeroViewport {
            width: 0,
            height: 1080
        })
    );

    let mut inf_jitter = ok;
    inf_jitter.jitter_offset[1] = f32::INFINITY;
    assert_eq!(
        validate_common_constants(&inf_jitter),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    let mut bad_near = ok;
    bad_near.camera_near = 0.0;
    assert_eq!(
        validate_common_constants(&bad_near),
        Err(StreamlineBridgeError::InvalidCameraPlanes)
    );

    let mut bad_fov = ok;
    bad_fov.camera_fov = core::f32::consts::PI;
    assert_eq!(
        validate_common_constants(&bad_fov),
        Err(StreamlineBridgeError::InvalidCameraProjection)
    );

    let mut bad_aspect = ok;
    bad_aspect.camera_aspect_ratio = -1.0;
    assert_eq!(
        validate_common_constants(&bad_aspect),
        Err(StreamlineBridgeError::InvalidCameraProjection)
    );

    // DLSS 5 guide config accepts exact MAX_STYLE_LOCK_BPS and rejects out-of-bounds entries.
    let mut cfg = Dlss5NeuralGuideConfig {
        artist_style_lock_bps: MAX_STYLE_LOCK_BPS,
        multi_bounce_weight_bps: MAX_STYLE_LOCK_BPS,
        ..Dlss5NeuralGuideConfig::default()
    };
    assert!(validate_dlss5_guide_config(&cfg).is_ok());

    cfg.multi_bounce_weight_bps = MAX_STYLE_LOCK_BPS + 1;
    assert_eq!(
        validate_dlss5_guide_config(&cfg),
        Err(StreamlineBridgeError::MultiBounceOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1,
        })
    );

    cfg.multi_bounce_weight_bps = 5_000;
    cfg.semantic_classes[0].fidelity_weight_bps = MAX_STYLE_LOCK_BPS + 1;
    assert_eq!(
        validate_dlss5_guide_config(&cfg),
        Err(StreamlineBridgeError::StyleLockOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1,
        })
    );

    // ReSTIR validator rejects contradictory OffWithDlssRr and DisabledWebGpu states.
    let bad_off_rr = RestirUpscalerPolicy {
        backend: UpscalerBackend::Fsr,
        mode: RestirIntegrationMode::OffWithDlssRr,
        restir_enabled: false,
        dlss_rr_active: false,
        active_light_count: 8,
        many_light_threshold: 64,
    };
    assert!(matches!(
        validate_restir_policy(&bad_off_rr),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));

    let mut bad_disabled_webgpu = resolve_restir_policy(UpscalerBackend::WasmTemporal, 8, false);
    bad_disabled_webgpu.mode = RestirIntegrationMode::DisabledWebGpu;
    bad_disabled_webgpu.restir_enabled = true;
    assert!(matches!(
        validate_restir_policy(&bad_disabled_webgpu),
        Err(UpscalerError::RestirPolicyConflict { .. })
    ));
}
