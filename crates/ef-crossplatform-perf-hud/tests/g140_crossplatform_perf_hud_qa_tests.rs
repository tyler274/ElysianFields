#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    AccessibilitySettings, AdaptiveQualityController, BROWSER_WASM_HEAP_BUDGET_MB,
    CrossPlatformPerfHud, DEFAULT_DOWNGRADE_HYSTERESIS_TICKS, DESKTOP_VRAM_BUDGET_MB,
    FPS_60_BUDGET_US, FPS_120_BUDGET_US, FPS_144_BUDGET_US, FRAME_WINDOW_LEN,
    FrameBudgetAlarmFlags, FrameProfiler, FrameSample, FrametimeBudgetVerdict, FrametimeTarget,
    GpuArenaTelemetry, HIGH_RTT_THRESHOLD_MS, MOBILE_MIN_TOUCH_TARGET_DP, MOBILE_VRAM_BUDGET_MB,
    MobileGraphicsApi, PerfHudError, PlatformCapabilities, PlatformTarget, RenderQualityTier,
    ThermalState, UpscalerSupport, VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT, VramHeadroomTier,
    VramSettingEstimateInput, WASM_VRAM_BUDGET_MB, WCAG_AAA_MIN_CONTRAST_X100,
    apply_zero_restart_preset_pure, compute_wcag_contrast_ratio_x100, estimate_vram_budget_pure,
    evaluate_p95_frametime_pure, highest_sustainable_fps_target_pure, nearest_rank_percentile,
    negotiate_tier, platform_vram_budget_mb_pure, relative_luminance,
    showcase_crossplatform_perf_hud,
};

#[test]
fn vram_estimator_and_frametime_budget_overflow_safety() {
    assert_eq!(VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        platform_vram_budget_mb_pure(PlatformTarget::Desktop),
        DESKTOP_VRAM_BUDGET_MB
    );
    assert_eq!(
        platform_vram_budget_mb_pure(PlatformTarget::BrowserWasm),
        WASM_VRAM_BUDGET_MB
    );
    assert_eq!(
        platform_vram_budget_mb_pure(PlatformTarget::Mobile),
        MOBILE_VRAM_BUDGET_MB
    );

    // Extreme u32::MAX inputs sum cleanly in u64 with zero overflow.
    let extreme = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: u32::MAX,
            solari_tlas_mb: u32::MAX,
            hosiery_hair_mb: u32::MAX,
            weather_rt_mb: u32::MAX,
        },
    );
    assert_eq!(extreme.total_estimated_mb, u64::from(u32::MAX) * 4);
    assert_eq!(extreme.usage_pct, 100);
    assert_eq!(extreme.headroom_mb, 0);
    assert_eq!(extreme.tier, VramHeadroomTier::OverBudget);

    // Exact Safe (< 85%), Warn (85..=94%), OverBudget (>= 95% or > budget) boundaries on WASM (1024 MiB).
    let safe_est = estimate_vram_budget_pure(
        PlatformTarget::BrowserWasm,
        VramSettingEstimateInput {
            textures_mb: 870,
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(safe_est.usage_pct, 84);
    assert_eq!(safe_est.tier, VramHeadroomTier::Safe);

    let warn_est = estimate_vram_budget_pure(
        PlatformTarget::BrowserWasm,
        VramSettingEstimateInput {
            textures_mb: 871,
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(warn_est.usage_pct, 85);
    assert_eq!(warn_est.tier, VramHeadroomTier::Warn);

    let crit_est = estimate_vram_budget_pure(
        PlatformTarget::BrowserWasm,
        VramSettingEstimateInput {
            textures_mb: 973,
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(crit_est.usage_pct, 95);
    assert_eq!(crit_est.tier, VramHeadroomTier::OverBudget);

    // Preset quality tier indices >= 3 clamp identically to Ultra.
    let ultra = apply_zero_restart_preset_pure(PlatformTarget::Desktop, 3, true, true, true);
    let huge_idx =
        apply_zero_restart_preset_pure(PlatformTarget::Desktop, u8::MAX, true, true, true);
    assert_eq!(ultra, huge_idx);

    // Frametime budget checks and u64::MAX overflow safety.
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps144, 0),
        (FrametimeBudgetVerdict::OnTarget, 0)
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps120, FPS_120_BUDGET_US),
        (FrametimeBudgetVerdict::NearBudget, 0)
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps60, FPS_60_BUDGET_US + 1),
        (FrametimeBudgetVerdict::OverBudget, 1)
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps60, u64::MAX),
        (
            FrametimeBudgetVerdict::OverBudget,
            u64::MAX - FPS_60_BUDGET_US
        )
    );

    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_144_BUDGET_US),
        Some(FrametimeTarget::Fps144)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_144_BUDGET_US + 1),
        Some(FrametimeTarget::Fps120)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_120_BUDGET_US + 1),
        Some(FrametimeTarget::Fps60)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_60_BUDGET_US + 1),
        None
    );
}

#[test]
fn platform_tier_negotiation_clamping_and_hysteresis() {
    // Desktop priority and fallback to DesktopHighSolari when VRAM < 12288 MiB.
    let low_vram_desktop = PlatformCapabilities::Desktop {
        gpu_name: "Mid GPU".to_owned(),
        vram_mb: 8_192,
        hardware_rt_cores: true,
        solari_supported: true,
        upscalers: UpscalerSupport {
            dlss_rr: false,
            fsr: true,
            xess: true,
        },
    };
    let d_prof = negotiate_tier(&low_vram_desktop);
    assert_eq!(d_prof.tier, RenderQualityTier::DesktopHighSolari);
    assert_eq!(d_prof.priority_rank, 1);

    // Browser WASM clamps declared heap budget strictly to <= BROWSER_WASM_HEAP_BUDGET_MB.
    let over_heap_wasm = PlatformCapabilities::BrowserWasm {
        webgpu_available: true,
        webgl2_available: true,
        coop_coep_isolated: false,
        wasm_heap_limit_mb: 4_096,
    };
    let w_prof = negotiate_tier(&over_heap_wasm);
    assert_eq!(w_prof.tier, RenderQualityTier::BrowserWebGpu);
    assert_eq!(w_prof.priority_rank, 2);
    assert_eq!(
        w_prof.wasm_heap_budget_mb,
        Some(BROWSER_WASM_HEAP_BUDGET_MB)
    );
    assert!(!w_prof.shared_array_buffer_enabled);

    let webgl2_wasm = PlatformCapabilities::BrowserWasm {
        webgpu_available: false,
        webgl2_available: true,
        coop_coep_isolated: true,
        wasm_heap_limit_mb: 128,
    };
    let gl2_prof = negotiate_tier(&webgl2_wasm);
    assert_eq!(gl2_prof.tier, RenderQualityTier::BrowserWebGl2Fallback);
    assert_eq!(gl2_prof.wasm_heap_budget_mb, Some(128));
    assert!(gl2_prof.shared_array_buffer_enabled);

    // Mobile enforces >= 48dp touch targets even when accessibility asks for less.
    let mobile_caps = PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::OpenGlEs,
        thermal_state: ThermalState::Nominal,
        battery_percent: 80,
        on_battery_saver: false,
    };
    let tiny_touch = AccessibilitySettings {
        touch_target_dp: 12,
        ..AccessibilitySettings::default()
    };
    let mobile_hud = CrossPlatformPerfHud::new(mobile_caps, tiny_touch);
    assert_eq!(
        mobile_hud.active_tier(),
        RenderQualityTier::MobileThermalSaver
    );
    assert!(mobile_hud.accessibility().touch_target_dp >= MOBILE_MIN_TOUCH_TARGET_DP);

    // FrameProfiler clamps capacity into 1..=FRAME_WINDOW_LEN.
    assert_eq!(FrameProfiler::new(0).capacity(), 1);
    assert_eq!(FrameProfiler::new(usize::MAX).capacity(), FRAME_WINDOW_LEN);

    // GpuArenaTelemetry bounds, zero-budget edge, underflow guard, and leak latch/clear.
    let mut arena = GpuArenaTelemetry::new(0);
    assert_eq!(arena.usage_pct(), 0);
    arena.record_alloc(64);
    assert_eq!(arena.usage_pct(), 100);
    assert!(!arena.record_free(65));
    assert!(arena.zero_leak_assert().is_err());
    assert_eq!(arena.snapshot().leaked_bytes, 64);
    assert!(arena.record_free(64));
    assert!(arena.zero_leak_assert().is_ok());
    assert_eq!(arena.snapshot().leaked_bytes, 0);

    // Saturating alloc at u64::MAX never wraps.
    let mut huge_arena = GpuArenaTelemetry::new(u64::MAX);
    huge_arena.record_alloc(u64::MAX);
    huge_arena.record_alloc(1_024);
    assert_eq!(huge_arena.snapshot().live_bytes, u64::MAX);

    // Hysteresis downgrades within Desktop family and never crosses into Browser/Mobile.
    let mut ctrl = AdaptiveQualityController::new(PlatformCapabilities::desktop_rtx_4090());
    for _ in 0..DEFAULT_DOWNGRADE_HYSTERESIS_TICKS {
        let _ = ctrl.evaluate_tick(20_000, 10);
    }
    assert_eq!(ctrl.active_tier(), RenderQualityTier::DesktopHighSolari);
    for _ in 0..(DEFAULT_DOWNGRADE_HYSTERESIS_TICKS * 2) {
        let ev = ctrl.evaluate_tick(20_000, 10);
        assert!(!ev.changed);
    }
    assert_eq!(ctrl.active_tier(), RenderQualityTier::DesktopHighSolari);
}

#[test]
fn integer_telemetry_and_accessibility_finiteness() {
    // u64::MAX frame samples compute exact u128 averages with zero overflow or NaN/Inf.
    let mut profiler = FrameProfiler::new(4);
    for _ in 0..4 {
        profiler.push(FrameSample {
            frame_us: u64::MAX,
            draw_calls: u32::MAX,
            hologram_summons: u32::MAX,
            network_rtt_ms: u32::MAX,
        });
    }
    let pct = profiler.percentiles();
    assert_eq!(pct.sample_count, 4);
    assert_eq!(pct.min_frame_us, u64::MAX);
    assert_eq!(pct.p50_frame_us, u64::MAX);
    assert_eq!(pct.p95_frame_us, u64::MAX);
    assert_eq!(pct.p99_frame_us, u64::MAX);
    assert_eq!(pct.max_frame_us, u64::MAX);
    assert_eq!(pct.avg_frame_us, u64::MAX);

    // nearest_rank_percentile clamps percentile bounds cleanly.
    let sorted = [10_u64, 20, 30, 40, 50];
    assert_eq!(nearest_rank_percentile(&sorted, 0), 10);
    assert_eq!(nearest_rank_percentile(&sorted, 101), 50);
    assert_eq!(nearest_rank_percentile(&sorted, usize::MAX), 50);

    // Only float path in default crate: relative_luminance stays finite in 0.0..=1.0.
    for rgb in [
        (0_u8, 0, 0),
        (255, 255, 255),
        (127, 128, 129),
        (255, 0, 0),
        (0, 255, 0),
        (0, 0, 255),
    ] {
        let lum = relative_luminance(rgb.0, rgb.1, rgb.2);
        assert!(lum.is_finite());
        assert!((0.0..=1.0).contains(&lum));
    }

    let c_ab = compute_wcag_contrast_ratio_x100("#000000", "#FFFFFF");
    let c_ba = compute_wcag_contrast_ratio_x100("#FFFFFF", "#000000");
    assert_eq!(c_ab, c_ba);
    assert_eq!(c_ab, Some(2_100));
    assert_eq!(
        compute_wcag_contrast_ratio_x100("#646464", "#646464"),
        Some(100)
    );
    assert_eq!(compute_wcag_contrast_ratio_x100("invalid", "#FFFFFF"), None);
}

#[test]
fn deterministic_snapshot_serialization_and_alarm_flags() {
    let build_hud = || {
        let mut hud =
            CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
        hud.arena_mut().record_alloc(180 * 1024 * 1024);
        hud.record_wasm_heap_mb(BROWSER_WASM_HEAP_BUDGET_MB + 10);
        let _ = hud.record_frame(FrameSample {
            frame_us: 55_000,
            draw_calls: 1_200,
            hologram_summons: 20,
            network_rtt_ms: HIGH_RTT_THRESHOLD_MS + 10,
        });
        assert!(
            hud.current_alarm_flags()
                .contains(FrameBudgetAlarmFlags::BROWSER_WEBGPU_BUDGET_BREACH)
        );
        let _ = hud.record_thermal_state(ThermalState::Serious);
        assert!(matches!(
            hud.zero_leak_assert(),
            Err(PerfHudError::GpuArenaLeak { .. })
        ));
        hud
    };

    let h1 = build_hud();
    let h2 = build_hud();
    assert_eq!(h1.snapshot(), h2.snapshot());
    assert_eq!(
        h1.snapshot_json().expect("serialize hud 1"),
        h2.snapshot_json().expect("serialize hud 2")
    );

    let flags = h1.current_alarm_flags();
    assert!(flags.contains(FrameBudgetAlarmFlags::FRAME_P95_BREACH));
    assert!(flags.contains(FrameBudgetAlarmFlags::FRAME_P99_SPIKE));
    assert!(flags.contains(FrameBudgetAlarmFlags::BROWSER_WEBGL2_BUDGET_BREACH));
    assert!(flags.contains(FrameBudgetAlarmFlags::DRAW_CALL_BREACH));
    assert!(flags.contains(FrameBudgetAlarmFlags::HOLOGRAM_SUMMON_BREACH));
    assert!(flags.contains(FrameBudgetAlarmFlags::GPU_ARENA_WATERMARK_HIGH));
    assert!(flags.contains(FrameBudgetAlarmFlags::GPU_ARENA_LEAK_DETECTED));
    assert!(flags.contains(FrameBudgetAlarmFlags::WASM_HEAP_BREACH));
    assert!(flags.contains(FrameBudgetAlarmFlags::HIGH_NETWORK_RTT));
    assert!(flags.contains(FrameBudgetAlarmFlags::THERMAL_THROTTLE_ACTIVE));
    assert!(flags.any_platform_budget_breach());

    // Unused upper bits are truncated cleanly.
    let truncated = FrameBudgetAlarmFlags::from_bits_truncate(u16::MAX);
    assert_eq!(truncated.bits(), (1 << 13) - 1);

    // Showcase determinism and WCAG AAA contrast floor.
    let s1 = showcase_crossplatform_perf_hud();
    let s2 = showcase_crossplatform_perf_hud();
    assert_eq!(s1, s2);
    assert!(s1.min_palette_contrast_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
}
