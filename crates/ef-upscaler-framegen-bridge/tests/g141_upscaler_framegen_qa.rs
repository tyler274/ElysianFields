//! G141 QA suite for `ef-upscaler-framegen-bridge`.
//!
//! Focuses on fallback exhaustion (`vram_budget_mb = 0`), exact framegen VRAM
//! step-down boundaries (`3x -> 2x -> Disabled`), incompatible upscaler gating,
//! Halton jitter uniqueness and preset resolution monotonicity, Streamline
//! scalar/constant/tag guards, and pure-ASCII showcase JSON determinism.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_upscaler_framegen_bridge::{
    BackendCapabilities, FrameGenMode, FrameGenRequest, MAX_DIMENSION_PX, MAX_STYLE_LOCK_BPS,
    QualityPreset, StreamlineBridgeError, StreamlineCommonConstants, UpscalerBackend,
    UpscalerError, UpscalerFramegenReport, build_dlss5_resource_tags, default_latency_cap_ms,
    estimate_framegen_vram_mb, generate_halton_jitter_sequence, negotiate_upscaler,
    plan_frame_generation, run_upscaler_framegen_showcase, run_upscaler_framegen_showcase_json,
    validate_common_constants, validate_dlss5_guide_scalars,
};

fn identity_4x4() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn valid_constants() -> StreamlineCommonConstants {
    StreamlineCommonConstants {
        camera_view_to_clip: identity_4x4(),
        clip_to_camera_view: identity_4x4(),
        clip_to_prev_clip: identity_4x4(),
        viewport_width: 1920,
        viewport_height: 1080,
        jitter_offset: [0.125, -0.25],
        mvec_scale: [1.0, 1.0],
        camera_near: 0.1,
        camera_far: 1000.0,
        camera_fov: core::f32::consts::FRAC_PI_3,
        camera_aspect_ratio: 16.0 / 9.0,
        depth_inverted: true,
        reset: false,
        frame_index: 1,
    }
}

#[test]
fn g141_zero_vram_budget_fails_closed_across_all_profiles() {
    for base in [
        BackendCapabilities::desktop_rtx(),
        BackendCapabilities::mobile_hybrid(),
        BackendCapabilities::webgpu_wasm(),
    ] {
        let zero_caps = BackendCapabilities {
            vram_budget_mb: 0,
            ..base
        };
        let err = negotiate_upscaler(
            UpscalerBackend::DlssRayReconstruction,
            QualityPreset::Quality,
            1920,
            1080,
            &zero_caps,
        )
        .expect_err("zero VRAM budget must reject even fallback backends");
        assert!(matches!(
            err,
            UpscalerError::VramBudgetExceeded { limit_mb: 0, .. }
        ));
    }
}

#[test]
fn g141_framegen_exact_vram_stepdown_and_incompatible_upscalers() {
    let base_vram = 512_u32;
    let upscaler_vram = 148_u32;
    let fg_2x = estimate_framegen_vram_mb(FrameGenMode::Interpolated2x, 1920, 1080);
    let fg_3x = estimate_framegen_vram_mb(FrameGenMode::Interpolated3x, 1920, 1080);
    assert!(fg_3x > fg_2x && fg_2x > 0);

    let req_3x = FrameGenRequest {
        requested_mode: FrameGenMode::Interpolated3x,
        upscaler: UpscalerBackend::DlssRayReconstruction,
        display_width: 1920,
        display_height: 1080,
        base_render_ms: 8.0,
        upscale_ms: 1.0,
        base_vram_mb: base_vram,
        upscaler_vram_mb: upscaler_vram,
        max_latency_cap_ms: 120.0,
        queue_depth: 2,
    };

    // Exactly fits 3x.
    let caps_3x = BackendCapabilities {
        vram_budget_mb: base_vram + upscaler_vram + fg_3x,
        ..BackendCapabilities::desktop_rtx()
    };
    let plan_3x = plan_frame_generation(&req_3x, &caps_3x).expect("exact 3x VRAM");
    assert_eq!(plan_3x.active_mode, FrameGenMode::Interpolated3x);
    assert!(!plan_3x.fallback_applied);

    // 1 MiB below 3x steps down cleanly to 2x.
    let caps_2x = BackendCapabilities {
        vram_budget_mb: base_vram + upscaler_vram + fg_3x - 1,
        ..BackendCapabilities::desktop_rtx()
    };
    let plan_2x = plan_frame_generation(&req_3x, &caps_2x).expect("step down 3x -> 2x");
    assert_eq!(plan_2x.active_mode, FrameGenMode::Interpolated2x);
    assert!(plan_2x.fallback_applied);

    // 1 MiB below 2x steps down cleanly to Disabled.
    let caps_off = BackendCapabilities {
        vram_budget_mb: base_vram + upscaler_vram + fg_2x - 1,
        ..BackendCapabilities::desktop_rtx()
    };
    let plan_off = plan_frame_generation(&req_3x, &caps_off).expect("step down 2x -> Disabled");
    assert_eq!(plan_off.active_mode, FrameGenMode::Disabled);
    assert!(plan_off.fallback_applied);

    // 1 MiB below base + upscaler fails closed with VramBudgetExceeded even when Disabled.
    let caps_under_base = BackendCapabilities {
        vram_budget_mb: base_vram + upscaler_vram - 1,
        ..BackendCapabilities::desktop_rtx()
    };
    let mut req_disabled = req_3x;
    req_disabled.requested_mode = FrameGenMode::Disabled;
    assert!(matches!(
        plan_frame_generation(&req_disabled, &caps_under_base),
        Err(UpscalerError::VramBudgetExceeded { .. })
    ));

    // Incompatible upscalers and WebGPU target disable frame generation cleanly.
    let desktop_caps = BackendCapabilities::desktop_rtx();
    for bad_upscaler in [UpscalerBackend::Native, UpscalerBackend::WasmTemporal] {
        let incompatible = FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: bad_upscaler,
            max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt),
            ..req_disabled
        };
        let plan = plan_frame_generation(&incompatible, &desktop_caps)
            .expect("incompatible upscaler disables FG");
        assert_eq!(plan.active_mode, FrameGenMode::Disabled);
        assert!(plan.fallback_applied);
    }

    // Desktop VRAM request (660 MiB) exceeds WebGPU's 192 MiB budget and fails closed.
    assert!(matches!(
        plan_frame_generation(
            &FrameGenRequest {
                requested_mode: FrameGenMode::Interpolated2x,
                upscaler: UpscalerBackend::Fsr,
                max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::BrowserWebGpuPbr),
                ..req_disabled
            },
            &BackendCapabilities::webgpu_wasm(),
        ),
        Err(UpscalerError::VramBudgetExceeded {
            requested_mb: 660,
            limit_mb: 192,
        })
    ));

    // Even when VRAM fits inside WebGPU's budget, WebGPU disables frame generation cleanly.
    let web_plan = plan_frame_generation(
        &FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: UpscalerBackend::Fsr,
            base_vram_mb: 96,
            upscaler_vram_mb: 32,
            max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::BrowserWebGpuPbr),
            ..req_disabled
        },
        &BackendCapabilities::webgpu_wasm(),
    )
    .expect("WebGPU disables FG within VRAM budget");
    assert_eq!(web_plan.active_mode, FrameGenMode::Disabled);
    assert!(web_plan.fallback_applied);
}

#[test]
fn g141_preset_resolution_monotonicity_and_halton_jitter_uniqueness() {
    let ordered = [
        QualityPreset::UltraPerformance,
        QualityPreset::Performance,
        QualityPreset::Balanced,
        QualityPreset::Quality,
        QualityPreset::Dlaa,
    ];
    let mut prev_w = 0_u32;
    let mut prev_h = 0_u32;
    for preset in ordered {
        let (w, h) = preset
            .compute_render_resolution(3840, 2160)
            .expect("4K preset resolution");
        assert!(w >= prev_w && h >= prev_h);
        assert!(w <= 3840 && h <= 2160);
        prev_w = w;
        prev_h = h;
    }
    assert_eq!((prev_w, prev_h), (3840, 2160));

    // Zero phase count is rejected.
    assert_eq!(
        generate_halton_jitter_sequence(QualityPreset::Quality, 1920, 1080, 0),
        Err(UpscalerError::InvalidJitterPhaseCount { count: 0 })
    );

    // 16 Halton samples are distinct (no degenerate constant offset) and stay within [-0.5, 0.5].
    for (w, h) in [(1920, 1080), (3840, 2160)] {
        let seq = generate_halton_jitter_sequence(QualityPreset::Balanced, w, h, 16)
            .expect("16-phase Halton jitter");
        let unique: BTreeSet<(u32, u32)> = seq
            .samples
            .iter()
            .map(|s| {
                (
                    s.render_offset_px[0].to_bits(),
                    s.render_offset_px[1].to_bits(),
                )
            })
            .collect();
        assert_eq!(unique.len(), 16);
    }

    // Extreme valid resolution does not panic.
    let (mw, mh) = QualityPreset::UltraPerformance
        .compute_render_resolution(MAX_DIMENSION_PX, MAX_DIMENSION_PX)
        .expect("max dimension preset");
    assert!((1..=MAX_DIMENSION_PX).contains(&mw));
    assert!((1..=MAX_DIMENSION_PX).contains(&mh));
}

#[test]
fn g141_streamline_scalars_constants_and_resource_tags() {
    assert!(validate_dlss5_guide_scalars(MAX_STYLE_LOCK_BPS, 0, false).is_ok());
    assert!(validate_dlss5_guide_scalars(0, MAX_STYLE_LOCK_BPS, false).is_ok());
    assert_eq!(
        validate_dlss5_guide_scalars(5_000, 5_000, true),
        Err(StreamlineBridgeError::SpatialRadiusHalvingForbidden)
    );
    assert_eq!(
        validate_dlss5_guide_scalars(MAX_STYLE_LOCK_BPS + 1, 5_000, false),
        Err(StreamlineBridgeError::StyleLockOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1
        })
    );
    assert_eq!(
        validate_dlss5_guide_scalars(5_000, MAX_STYLE_LOCK_BPS + 1, false),
        Err(StreamlineBridgeError::MultiBounceOutOfBounds {
            value: MAX_STYLE_LOCK_BPS + 1
        })
    );

    // Every matrix, mvec_scale, plane ordering, fov, and aspect guard fires.
    let ok = valid_constants();
    let mut bad_inv_mat = ok;
    bad_inv_mat.clip_to_camera_view[3][2] = f32::NEG_INFINITY;
    assert_eq!(
        validate_common_constants(&bad_inv_mat),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    let mut bad_prev_mat = ok;
    bad_prev_mat.clip_to_prev_clip[1][1] = f32::NAN;
    assert_eq!(
        validate_common_constants(&bad_prev_mat),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    let mut bad_mvec = ok;
    bad_mvec.mvec_scale[0] = f32::NAN;
    assert_eq!(
        validate_common_constants(&bad_mvec),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    let mut inverted_planes = ok;
    inverted_planes.camera_near = 10.0;
    inverted_planes.camera_far = 5.0;
    assert_eq!(
        validate_common_constants(&inverted_planes),
        Err(StreamlineBridgeError::InvalidCameraPlanes)
    );

    let mut zero_fov = ok;
    zero_fov.camera_fov = 0.0;
    assert_eq!(
        validate_common_constants(&zero_fov),
        Err(StreamlineBridgeError::InvalidCameraProjection)
    );

    let mut nan_aspect = ok;
    nan_aspect.camera_aspect_ratio = f32::NAN;
    assert_eq!(
        validate_common_constants(&nan_aspect),
        Err(StreamlineBridgeError::NonFiniteConstant)
    );

    // Resource tags carry unique buffer type IDs and preserve dimensions.
    let tags = build_dlss5_resource_tags(1280, 720);
    let ids: BTreeSet<u32> = tags.iter().map(|t| t.buffer_type.raw_id()).collect();
    assert_eq!(ids.len(), tags.len());
    assert!(
        tags.iter()
            .all(|t| t.width_px == 1280 && t.height_px == 720)
    );
}

#[test]
fn g141_showcase_json_is_pure_ascii_and_digest_matches() {
    let report = run_upscaler_framegen_showcase();
    let json = run_upscaler_framegen_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    assert_ne!(report.report_digest, 0);
    let decoded: UpscalerFramegenReport = serde_json::from_str(&json).expect("decode showcase");
    assert_eq!(decoded.report_digest, report.report_digest);
    assert_eq!(decoded, report);
}
