//! Wave G141 QA integration tests for `ef-crossplatform-perf-hud`.
//!
//! Covers VRAM budget estimation and clamping, colorblind palette WCAG AAA
//! parity, zero-restart platform/thermal transitions and alarm flags, and
//! deterministic snapshots and showcase JSON.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_crossplatform_perf_hud::{
    AccessibilitySettings, BROWSER_WASM_HEAP_BUDGET_MB, ColorblindPalette, CrossPlatformPerfHud,
    DESKTOP_VRAM_BUDGET_MB, FPS_60_BUDGET_US, FPS_120_BUDGET_US, FPS_144_BUDGET_US,
    FRAME_WINDOW_LEN, FrameBudgetAlarmFlags, FrameSample, FrametimeBudgetVerdict, FrametimeTarget,
    HIGH_RTT_THRESHOLD_MS, MOBILE_VRAM_BUDGET_MB, ManaColor, PerfHudError, PerfHudSnapshot,
    PlatformCapabilities, PlatformTarget, RenderQualityTier, ThermalState, VramHeadroomTier,
    VramSettingEstimateInput, WASM_VRAM_BUDGET_MB, WCAG_AAA_MIN_CONTRAST_X100,
    apply_zero_restart_preset_pure, build_mana_palette, estimate_vram_budget_pure,
    evaluate_p95_frametime_pure, format_mana_cost_accessible, highest_sustainable_fps_target_pure,
    parse_hex_rgb, platform_vram_budget_mb_pure, showcase_crossplatform_perf_hud,
};

#[test]
fn vram_budget_estimation_clamping_and_frametime_verdicts() {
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

    for target in [
        PlatformTarget::Desktop,
        PlatformTarget::BrowserWasm,
        PlatformTarget::Mobile,
    ] {
        let extreme = estimate_vram_budget_pure(
            target,
            VramSettingEstimateInput {
                textures_mb: u32::MAX,
                solari_tlas_mb: u32::MAX,
                hosiery_hair_mb: u32::MAX,
                weather_rt_mb: u32::MAX,
            },
        );
        assert_eq!(extreme.usage_pct, 100);
        assert_eq!(extreme.headroom_mb, 0);
        assert_eq!(extreme.tier, VramHeadroomTier::OverBudget);

        let mut prev_total = 0u64;
        for q in 0u8..=3 {
            let est = apply_zero_restart_preset_pure(target, q, true, true, true);
            assert!(est.total_estimated_mb >= prev_total);
            assert!(est.usage_pct <= 100);
            prev_total = est.total_estimated_mb;
        }
    }

    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_144_BUDGET_US),
        Some(FrametimeTarget::Fps144)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_120_BUDGET_US),
        Some(FrametimeTarget::Fps120)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_60_BUDGET_US),
        Some(FrametimeTarget::Fps60)
    );
    assert_eq!(
        highest_sustainable_fps_target_pure(FPS_60_BUDGET_US + 1),
        None
    );

    let (verdict, over_by) = evaluate_p95_frametime_pure(FrametimeTarget::Fps120, u64::MAX);
    assert_eq!(verdict, FrametimeBudgetVerdict::OverBudget);
    assert_eq!(over_by, u64::MAX - FPS_120_BUDGET_US);
}

#[test]
fn colorblind_palettes_meet_wcag_aaa_and_non_color_distinction() {
    for palette in ColorblindPalette::ALL {
        let glyphs = build_mana_palette(palette);
        assert_eq!(glyphs.len(), ManaColor::ALL.len());

        let mut letters = BTreeSet::new();
        let mut shapes = BTreeSet::new();
        let mut symbols = BTreeSet::new();
        for glyph in &glyphs {
            assert!(letters.insert(glyph.letter_badge.as_str()));
            assert!(shapes.insert(glyph.shape_name.as_str()));
            assert!(symbols.insert(glyph.ascii_symbol.as_str()));
            assert!(parse_hex_rgb(&glyph.foreground_hex).is_some());
            assert!(parse_hex_rgb(&glyph.background_hex).is_some());
            assert!(
                glyph.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100,
                "palette {palette:?} color {:?} contrast {} < {WCAG_AAA_MIN_CONTRAST_X100}",
                glyph.color,
                glyph.contrast_ratio_x100
            );
        }
    }

    let spoken = format_mana_cost_accessible("2WUBRGC");
    for label in [
        "sunburst", "droplet", "crescent", "triangle", "hexagon", "diamond",
    ] {
        assert!(spoken.contains(label), "missing shape label {label}");
    }
    assert_eq!(format_mana_cost_accessible(""), "zero mana");

    let reduced = AccessibilitySettings {
        reduced_motion: true,
        ..AccessibilitySettings::default()
    };
    assert_eq!(reduced.effective_summon_duration_ms(1_500), 0);
}

#[test]
fn zero_restart_hud_transitions_thermal_and_alarm_flags() {
    let mut mobile =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::mobile_vulkan_nominal());
    assert_eq!(mobile.active_tier(), RenderQualityTier::MobileVulkanMetal);
    let thermal = mobile.record_thermal_state(ThermalState::Serious);
    assert!(thermal.changed);
    assert_eq!(mobile.active_tier(), RenderQualityTier::MobileThermalSaver);
    assert!(
        mobile
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::THERMAL_THROTTLE_ACTIVE)
    );

    let mut wasm =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
    wasm.record_wasm_heap_mb(BROWSER_WASM_HEAP_BUDGET_MB + 1);
    assert!(
        wasm.alarm_flags()
            .contains(FrameBudgetAlarmFlags::WASM_HEAP_BREACH)
    );
    let _ = wasm.record_frame(FrameSample {
        frame_us: 20_000,
        draw_calls: 100,
        hologram_summons: 2,
        network_rtt_ms: HIGH_RTT_THRESHOLD_MS + 10,
    });
    assert!(
        wasm.alarm_flags()
            .contains(FrameBudgetAlarmFlags::HIGH_NETWORK_RTT)
    );
    assert!(
        wasm.alarm_flags()
            .contains(FrameBudgetAlarmFlags::BROWSER_WEBGPU_BUDGET_BREACH)
    );

    wasm.arena_mut().record_alloc(2048);
    assert_eq!(
        wasm.zero_leak_assert(),
        Err(PerfHudError::GpuArenaLeak { leaked_bytes: 2048 })
    );
    assert!(
        wasm.current_alarm_flags()
            .contains(FrameBudgetAlarmFlags::GPU_ARENA_LEAK_DETECTED)
    );
    assert!(wasm.arena_mut().record_free(2048));
    assert!(wasm.zero_leak_assert().is_ok());

    let mut desktop = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    for i in 0..FRAME_WINDOW_LEN {
        let _ = desktop.record_frame(FrameSample {
            frame_us: 5_000 + (i as u64) * 10,
            draw_calls: 500,
            hologram_summons: 4,
            network_rtt_ms: 15,
        });
    }
    let snap = desktop.snapshot();
    assert_eq!(snap.percentiles.sample_count, FRAME_WINDOW_LEN);
    assert!(snap.percentiles.min_frame_us <= snap.percentiles.p50_frame_us);
    assert!(snap.percentiles.p50_frame_us <= snap.percentiles.p95_frame_us);
    assert!(snap.percentiles.p95_frame_us <= snap.percentiles.p99_frame_us);
    assert!(snap.percentiles.p99_frame_us <= snap.percentiles.max_frame_us);
}

#[test]
fn perf_hud_snapshot_and_showcase_json_are_deterministic() {
    let s1 = showcase_crossplatform_perf_hud();
    let s2 = showcase_crossplatform_perf_hud();
    assert_eq!(s1, s2);
    assert!(s1.min_palette_contrast_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
    assert_eq!(s1.mana_pip_count, ManaColor::ALL.len());

    let showcase_json = serde_json::to_string(&s1).expect("serialize showcase");
    assert!(showcase_json.is_ascii());

    let hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let snap_a = hud.snapshot_json().expect("snapshot json a");
    let snap_b = hud.snapshot_json().expect("snapshot json b");
    assert_eq!(snap_a, snap_b);
    assert!(snap_a.is_ascii());
    let decoded: PerfHudSnapshot = serde_json::from_str(&snap_a).expect("round-trip snapshot");
    assert_eq!(decoded, hud.snapshot());
}
