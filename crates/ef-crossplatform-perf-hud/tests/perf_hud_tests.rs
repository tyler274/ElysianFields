#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_crossplatform_perf_hud::{
    AccessibilitySettings, AdaptiveQualityController, BROWSER_WASM_HEAP_BUDGET_MB,
    BudgetBreachAlert, ColorblindPalette, CrossPlatformPerfHud, FRAME_WINDOW_LEN,
    FrameBudgetAlarmFlags, FrameProfiler, FrameSample, GpuArenaTelemetry, HysteresisConfig,
    LivePoliteness, MOBILE_MIN_TOUCH_TARGET_DP, ManaColor, MobileGraphicsApi, NarrationTrigger,
    PerfHudError, PerfHudSnapshot, PlatformCapabilities, PlatformTarget, RenderQualityTier,
    ScreenReaderRole, SummonShaderMode, ThermalState, TransitionReason, UpscalerMode,
    UpscalerSupport, WCAG_AAA_MIN_CONTRAST_X100, build_mana_palette,
    compute_wcag_contrast_ratio_x100, nearest_rank_percentile, negotiate_tier,
    showcase_crossplatform_perf_hud,
};

#[test]
fn desktop_rtx_4090_negotiates_ultra_raytraced_tier() {
    let profile = negotiate_tier(&PlatformCapabilities::desktop_rtx_4090());
    assert_eq!(profile.platform_target, PlatformTarget::Desktop);
    assert_eq!(profile.priority_rank, 1);
    assert_eq!(profile.tier, RenderQualityTier::DesktopUltraRaytraced);
    assert!(profile.hardware_raytracing);
    assert!(profile.solari_lighting);
    assert_eq!(profile.upscaler, UpscalerMode::DlssRr);
    assert_eq!(profile.physics_tick_hz, 120);
    assert_eq!(profile.target_fps, 120);
    assert_eq!(profile.frame_budget_us, 8_333);
    assert_eq!(profile.summon_shaders, SummonShaderMode::Full3D);
    assert!(profile.wasm_heap_budget_mb.is_none());
}

#[test]
fn desktop_upscaler_fallback_prefers_dlss_then_fsr_then_xess_then_none() {
    let fsr_caps = PlatformCapabilities::Desktop {
        gpu_name: "RX 7900 XTX".to_string(),
        vram_mb: 24_576,
        hardware_rt_cores: true,
        solari_supported: true,
        upscalers: UpscalerSupport {
            dlss_rr: false,
            fsr: true,
            xess: true,
        },
    };
    assert_eq!(negotiate_tier(&fsr_caps).upscaler, UpscalerMode::Fsr);

    let xess_caps = PlatformCapabilities::Desktop {
        gpu_name: "Arc A770".to_string(),
        vram_mb: 16_384,
        hardware_rt_cores: true,
        solari_supported: true,
        upscalers: UpscalerSupport {
            dlss_rr: false,
            fsr: false,
            xess: true,
        },
    };
    assert_eq!(negotiate_tier(&xess_caps).upscaler, UpscalerMode::XeSs);

    let none_caps = PlatformCapabilities::Desktop {
        gpu_name: "Baseline GPU".to_string(),
        vram_mb: 8_192,
        hardware_rt_cores: false,
        solari_supported: true,
        upscalers: UpscalerSupport::default(),
    };
    let profile = negotiate_tier(&none_caps);
    assert_eq!(profile.tier, RenderQualityTier::DesktopHighSolari);
    assert_eq!(profile.upscaler, UpscalerMode::None);
    assert!(!profile.hardware_raytracing);
    assert!(profile.solari_lighting);
    assert_eq!(profile.physics_tick_hz, 120);
}

#[test]
fn desktop_without_solari_or_low_vram_falls_back_to_high_solari_tier() {
    let low_vram = PlatformCapabilities::Desktop {
        gpu_name: "Mid GPU".to_string(),
        vram_mb: 8_192,
        hardware_rt_cores: true,
        solari_supported: true,
        upscalers: UpscalerSupport {
            dlss_rr: true,
            fsr: false,
            xess: false,
        },
    };
    let profile = negotiate_tier(&low_vram);
    assert_eq!(profile.tier, RenderQualityTier::DesktopHighSolari);
    assert_eq!(profile.frame_budget_us, 16_667);
    assert_eq!(profile.target_fps, 60);
}

#[test]
fn browser_webgpu_isolated_negotiates_tier_with_coop_coep_and_256mb_heap() {
    let profile = negotiate_tier(&PlatformCapabilities::browser_webgpu_isolated());
    assert_eq!(profile.platform_target, PlatformTarget::BrowserWasm);
    assert_eq!(profile.priority_rank, 2);
    assert_eq!(profile.tier, RenderQualityTier::BrowserWebGpu);
    assert!(profile.shared_array_buffer_enabled);
    assert_eq!(
        profile.wasm_heap_budget_mb,
        Some(BROWSER_WASM_HEAP_BUDGET_MB)
    );
    assert_eq!(profile.summon_shaders, SummonShaderMode::Streamlined);
    assert_eq!(profile.target_fps, 60);
}

#[test]
fn browser_wasm_heap_is_clamped_to_256mb_budget() {
    let oversized_heap = PlatformCapabilities::BrowserWasm {
        webgpu_available: true,
        webgl2_available: true,
        coop_coep_isolated: false,
        wasm_heap_limit_mb: 1_024,
    };
    let profile = negotiate_tier(&oversized_heap);
    assert_eq!(profile.tier, RenderQualityTier::BrowserWebGpu);
    assert!(!profile.shared_array_buffer_enabled);
    assert_eq!(
        profile.wasm_heap_budget_mb,
        Some(BROWSER_WASM_HEAP_BUDGET_MB)
    );
}

#[test]
fn browser_without_webgpu_falls_back_to_webgl2() {
    let webgl_only = PlatformCapabilities::BrowserWasm {
        webgpu_available: false,
        webgl2_available: true,
        coop_coep_isolated: false,
        wasm_heap_limit_mb: 192,
    };
    let profile = negotiate_tier(&webgl_only);
    assert_eq!(profile.tier, RenderQualityTier::BrowserWebGl2Fallback);
    assert_eq!(profile.summon_shaders, SummonShaderMode::Minimal);
    assert_eq!(profile.target_fps, 30);
    assert_eq!(profile.frame_budget_us, 33_333);
    assert_eq!(profile.wasm_heap_budget_mb, Some(192));
    assert!(!profile.shared_array_buffer_enabled);
}

#[test]
fn mobile_vulkan_and_metal_negotiate_with_48dp_touch_targets() {
    let vulkan = negotiate_tier(&PlatformCapabilities::mobile_vulkan_nominal());
    assert_eq!(vulkan.platform_target, PlatformTarget::Mobile);
    assert_eq!(vulkan.priority_rank, 3);
    assert_eq!(vulkan.tier, RenderQualityTier::MobileVulkanMetal);
    assert!(vulkan.min_touch_target_dp >= MOBILE_MIN_TOUCH_TARGET_DP);
    assert_eq!(vulkan.target_fps, 60);

    let metal = negotiate_tier(&PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::Metal,
        thermal_state: ThermalState::Fair,
        battery_percent: 60,
        on_battery_saver: false,
    });
    assert_eq!(metal.tier, RenderQualityTier::MobileVulkanMetal);
    assert!(metal.min_touch_target_dp >= 48);
}

#[test]
fn mobile_thermal_battery_saver_and_gles_select_thermal_saver_30fps() {
    let thermal = negotiate_tier(&PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::Vulkan,
        thermal_state: ThermalState::Serious,
        battery_percent: 90,
        on_battery_saver: false,
    });
    assert_eq!(thermal.tier, RenderQualityTier::MobileThermalSaver);
    assert_eq!(thermal.target_fps, 30);
    assert_eq!(thermal.min_touch_target_dp, 48);

    let battery_low = negotiate_tier(&PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::Metal,
        thermal_state: ThermalState::Nominal,
        battery_percent: 15,
        on_battery_saver: false,
    });
    assert_eq!(battery_low.tier, RenderQualityTier::MobileThermalSaver);
    assert_eq!(battery_low.target_fps, 30);

    let saver = negotiate_tier(&PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::Vulkan,
        thermal_state: ThermalState::Nominal,
        battery_percent: 70,
        on_battery_saver: true,
    });
    assert_eq!(saver.tier, RenderQualityTier::MobileThermalSaver);

    let gles = negotiate_tier(&PlatformCapabilities::Mobile {
        graphics_api: MobileGraphicsApi::OpenGlEs,
        thermal_state: ThermalState::Nominal,
        battery_percent: 100,
        on_battery_saver: false,
    });
    assert_eq!(gles.tier, RenderQualityTier::MobileThermalSaver);
}

#[test]
fn platform_priority_order_is_strictly_desktop_browser_mobile() {
    assert!(PlatformTarget::Desktop < PlatformTarget::BrowserWasm);
    assert!(PlatformTarget::BrowserWasm < PlatformTarget::Mobile);
    assert_eq!(PlatformTarget::Desktop.priority_rank(), 1);
    assert_eq!(PlatformTarget::BrowserWasm.priority_rank(), 2);
    assert_eq!(PlatformTarget::Mobile.priority_rank(), 3);
    assert_eq!(RenderQualityTier::ALL.len(), 6);
    assert_eq!(RenderQualityTier::ALL[0].priority_rank(), 1);
    assert_eq!(RenderQualityTier::ALL[2].priority_rank(), 2);
    assert_eq!(RenderQualityTier::ALL[4].priority_rank(), 3);
}

#[test]
fn adaptive_hysteresis_downgrades_after_streak_and_recovers_after_cooldown() {
    let config = HysteresisConfig {
        downgrade_ticks: 3,
        upgrade_ticks: 4,
        cooldown_ticks: 2,
        arena_high_pct: 85,
        arena_critical_pct: 95,
        upgrade_headroom_pct: 70,
    };
    let mut ctrl =
        AdaptiveQualityController::with_config(PlatformCapabilities::desktop_rtx_4090(), config);
    assert_eq!(ctrl.active_tier(), RenderQualityTier::DesktopUltraRaytraced);

    // First two over-budget ticks hold the tier.
    assert!(!ctrl.evaluate_tick(10_500, 40).changed);
    assert!(!ctrl.evaluate_tick(10_500, 40).changed);

    // Third tick triggers downgrade to DesktopHighSolari.
    let down = ctrl.evaluate_tick(10_500, 40);
    assert!(down.changed);
    assert_eq!(down.from, RenderQualityTier::DesktopUltraRaytraced);
    assert_eq!(down.to, RenderQualityTier::DesktopHighSolari);
    assert_eq!(down.reason, TransitionReason::FrameBudgetExceeded);

    // Even with plenty of headroom (5,000 us <= 70% of 16,667 us = 11,666 us), cooldown blocks upgrade.
    assert!(!ctrl.evaluate_tick(5_000, 20).changed); // cooldown 2 -> 1
    assert!(!ctrl.evaluate_tick(5_000, 20).changed); // cooldown 1 -> 0
    assert!(!ctrl.evaluate_tick(5_000, 20).changed); // streak 1
    assert!(!ctrl.evaluate_tick(5_000, 20).changed); // streak 2
    assert!(!ctrl.evaluate_tick(5_000, 20).changed); // streak 3
    let up = ctrl.evaluate_tick(5_000, 20); // streak 4 -> upgrade
    assert!(up.changed);
    assert_eq!(up.to, RenderQualityTier::DesktopUltraRaytraced);
    assert_eq!(up.reason, TransitionReason::HeadroomRecovered);
    assert_eq!(ctrl.transition_count(), 2);

    // Never upgrades past ceiling tier.
    for _ in 0..20 {
        assert!(!ctrl.evaluate_tick(2_000, 10).changed);
    }
    assert_eq!(ctrl.active_tier(), RenderQualityTier::DesktopUltraRaytraced);
}

#[test]
fn adaptive_hysteresis_emergency_downgrade_on_critical_arena_and_thermal() {
    let mut ctrl = AdaptiveQualityController::new(PlatformCapabilities::browser_webgpu_isolated());
    let ev = ctrl.evaluate_tick(10_000, 96);
    assert!(ev.changed);
    assert_eq!(ev.to, RenderQualityTier::BrowserWebGl2Fallback);
    assert_eq!(ev.reason, TransitionReason::ArenaWatermarkHigh);

    let mut mobile = AdaptiveQualityController::new(PlatformCapabilities::mobile_vulkan_nominal());
    let thermal = mobile.set_thermal_state(ThermalState::Critical);
    assert!(thermal.changed);
    assert_eq!(thermal.to, RenderQualityTier::MobileThermalSaver);
    assert_eq!(thermal.reason, TransitionReason::ThermalThrottle);
}

#[test]
fn adaptive_hysteresis_downgrades_on_sustained_high_arena_watermark() {
    let mut ctrl = AdaptiveQualityController::with_config(
        PlatformCapabilities::desktop_rtx_4090(),
        HysteresisConfig {
            downgrade_ticks: 2,
            ..HysteresisConfig::default()
        },
    );
    assert!(!ctrl.evaluate_tick(6_000, 88).changed);
    let ev = ctrl.evaluate_tick(6_000, 89);
    assert!(ev.changed);
    assert_eq!(ev.reason, TransitionReason::ArenaWatermarkHigh);
    assert_eq!(ev.to, RenderQualityTier::DesktopHighSolari);
}

#[test]
fn mobile_battery_saver_event_updates_hud_tier_and_target_fps() {
    let mut hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::mobile_vulkan_nominal());
    assert_eq!(hud.active_tier(), RenderQualityTier::MobileVulkanMetal);
    let ev = hud.record_battery(18, true);
    assert!(ev.changed);
    assert_eq!(ev.reason, TransitionReason::BatterySaver);
    assert_eq!(hud.active_tier(), RenderQualityTier::MobileThermalSaver);
    assert_eq!(hud.active_profile().target_fps, 30);
}

#[test]
fn integer_percentiles_exact_for_100_and_120_frame_windows() {
    let sorted_100: Vec<u64> = (1..=100).collect();
    assert_eq!(nearest_rank_percentile(&sorted_100, 50), 50);
    assert_eq!(nearest_rank_percentile(&sorted_100, 95), 95);
    assert_eq!(nearest_rank_percentile(&sorted_100, 99), 99);

    let mut profiler = FrameProfiler::new(FRAME_WINDOW_LEN);
    for v in (1..=120).rev() {
        profiler.push(FrameSample {
            frame_us: v * 100,
            draw_calls: 100,
            hologram_summons: 2,
            network_rtt_ms: 20,
        });
    }
    let pct = profiler.percentiles();
    assert_eq!(pct.sample_count, 120);
    assert_eq!(pct.min_frame_us, 100);
    assert_eq!(pct.p50_frame_us, 6_000);
    assert_eq!(pct.p95_frame_us, 11_400);
    assert_eq!(pct.p99_frame_us, 11_900);
    assert_eq!(pct.max_frame_us, 12_000);
    assert_eq!(pct.avg_frame_us, 6_050);
}

#[test]
fn empty_frame_profiler_returns_zeroed_percentiles() {
    let profiler = FrameProfiler::default();
    assert!(profiler.is_empty());
    let pct = profiler.percentiles();
    assert_eq!(pct.sample_count, 0);
    assert_eq!(pct.p50_frame_us, 0);
    assert_eq!(pct.p95_frame_us, 0);
    assert_eq!(pct.p99_frame_us, 0);
}

#[test]
fn rolling_120_frame_window_evicts_oldest_samples() {
    let mut profiler = FrameProfiler::new(FRAME_WINDOW_LEN);
    for i in 1..=200 {
        profiler.push(FrameSample {
            frame_us: i * 10,
            draw_calls: 50,
            hologram_summons: 1,
            network_rtt_ms: 15,
        });
    }
    assert_eq!(profiler.len(), FRAME_WINDOW_LEN);
    let pct = profiler.percentiles();
    assert_eq!(pct.min_frame_us, 810); // sample #81
    assert_eq!(pct.max_frame_us, 2_000); // sample #200
}

#[test]
fn gpu_arena_tracks_alloc_free_peak_and_rejects_underflow() {
    let mut arena = GpuArenaTelemetry::new(1_000);
    arena.record_alloc(400);
    arena.record_alloc(500);
    assert_eq!(arena.usage_pct(), 90);
    assert!(!arena.record_free(1_200)); // underflow rejected
    assert!(arena.record_free(600));
    let snap = arena.snapshot();
    assert_eq!(snap.allocated_bytes, 900);
    assert_eq!(snap.freed_bytes, 600);
    assert_eq!(snap.live_bytes, 300);
    assert_eq!(snap.peak_bytes, 900);
    assert_eq!(snap.usage_pct, 30);
}

#[test]
fn gpu_arena_zero_leak_assert_triggers_alert_until_freed() {
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    hud.arena_mut().record_alloc(4_096);
    let err = hud.zero_leak_assert().unwrap_err();
    assert_eq!(
        err,
        PerfHudError::GpuArenaLeak {
            leaked_bytes: 4_096
        }
    );

    let snap = hud.snapshot();
    assert!(
        snap.alerts
            .contains(&BudgetBreachAlert::GpuArenaLeakDetected {
                leaked_bytes: 4_096,
            })
    );

    assert!(hud.arena_mut().record_free(4_096));
    assert!(hud.zero_leak_assert().is_ok());
    assert!(hud.snapshot().alerts.is_empty());
}

#[test]
fn hud_snapshot_emits_all_budget_breach_alerts() {
    let mut hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
    hud.record_wasm_heap_mb(300);
    hud.arena_mut().record_alloc(180 * 1024 * 1024); // > 85% of 192 MiB
    let _ = hud.record_frame(FrameSample {
        frame_us: 60_000, // > 16,667 and > 150% P99 even after WebGL2 thermal fallback (33,333)
        draw_calls: 1_200,
        hologram_summons: 20,
        network_rtt_ms: 210,
    });
    let _ = hud.record_thermal_state(ThermalState::Serious);
    let snap = hud.snapshot();
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::FrameTimeP95Breach { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::FrameTimeP99Spike { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::DrawCallBudgetBreach { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::HologramSummonBudgetBreach { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::GpuArenaWatermarkHigh { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::WasmHeapBudgetBreach { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::HighNetworkRtt { .. }))
    );
    assert!(
        snap.alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::ThermalThrottleActive { .. }))
    );
}

#[test]
fn all_five_colorblind_palettes_pass_wcag_aaa_contrast() {
    assert_eq!(ColorblindPalette::ALL.len(), 5);
    for palette in ColorblindPalette::ALL {
        let glyphs = build_mana_palette(palette);
        assert_eq!(glyphs.len(), 6);
        for glyph in glyphs {
            let computed =
                compute_wcag_contrast_ratio_x100(&glyph.foreground_hex, &glyph.background_hex)
                    .expect("valid hex pair");
            assert_eq!(glyph.contrast_ratio_x100, computed);
            assert!(
                computed >= WCAG_AAA_MIN_CONTRAST_X100,
                "palette {:?} color {:?} contrast {} < 700 (fg={}, bg={})",
                palette,
                glyph.color,
                computed,
                glyph.foreground_hex,
                glyph.background_hex
            );
        }
    }
}

#[test]
fn mana_pip_badges_have_unique_non_color_shapes_letters_and_symbols() {
    let glyphs = build_mana_palette(ColorblindPalette::Deuteranopia);
    let letters: BTreeSet<_> = glyphs.iter().map(|g| g.letter_badge.as_str()).collect();
    let shapes: BTreeSet<_> = glyphs.iter().map(|g| g.shape_name.as_str()).collect();
    let symbols: BTreeSet<_> = glyphs.iter().map(|g| g.ascii_symbol.as_str()).collect();
    assert_eq!(letters.len(), 6);
    assert_eq!(shapes.len(), 6);
    assert_eq!(symbols.len(), 6);
    assert_eq!(glyphs[0].color, ManaColor::White);
    assert_eq!(glyphs[0].letter_badge, "W");
    assert_eq!(glyphs[5].color, ManaColor::Colorless);
    assert_eq!(glyphs[5].letter_badge, "C");
}

#[test]
fn screen_reader_narrates_card_cast_with_accessible_mana_shapes() {
    let settings = AccessibilitySettings {
        palette: ColorblindPalette::Protanopia,
        reduced_motion: true,
        ..AccessibilitySettings::default()
    };
    let hud = CrossPlatformPerfHud::new(PlatformCapabilities::desktop_rtx_4090(), settings);
    let ann = hud.narrate(&NarrationTrigger::CardCast {
        caster: "Alice".to_string(),
        card_name: "Solar Lance".to_string(),
        mana_cost: "1WR".to_string(),
        targets: vec!["Goblin".to_string()],
    });
    assert_eq!(ann.role, ScreenReaderRole::LiveRegion);
    assert_eq!(ann.politeness, LivePoliteness::Polite);
    assert!(ann.description.contains("W (sunburst)"));
    assert!(ann.description.contains("R (triangle)"));
    assert!(ann.description.contains("Summon animation skipped."));
}

#[test]
fn screen_reader_narrates_combat_life_commander_and_priority_events() {
    let hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());

    let dmg = hud.narrate(&NarrationTrigger::CombatDamage {
        source: "Star Dragon".to_string(),
        target: "Bob".to_string(),
        amount: 7,
        is_commander_damage: true,
    });
    assert_eq!(dmg.role, ScreenReaderRole::Alert);
    assert_eq!(dmg.politeness, LivePoliteness::Assertive);
    assert!(dmg.description.contains("commander combat damage"));

    let lethal_life = hud.narrate(&NarrationTrigger::LifeUpdate {
        player: "Bob".to_string(),
        old_life: 5,
        new_life: 0,
    });
    assert_eq!(lethal_life.politeness, LivePoliteness::Assertive);
    assert_eq!(lethal_life.priority, 5);

    let gain_life = hud.narrate(&NarrationTrigger::LifeUpdate {
        player: "Alice".to_string(),
        old_life: 20,
        new_life: 24,
    });
    assert_eq!(gain_life.politeness, LivePoliteness::Polite);
    assert!(gain_life.description.contains("gains 4 life"));

    let cmdr = hud.narrate(&NarrationTrigger::CommanderDamageUpdate {
        victim: "Bob".to_string(),
        commander_owner: "Alice".to_string(),
        commander_name: "Astral Regent".to_string(),
        total_damage: 21,
    });
    assert_eq!(cmdr.politeness, LivePoliteness::Assertive);
    assert!(cmdr.description.contains("Lethal commander damage."));

    let prio = hud.narrate(&NarrationTrigger::PriorityPrompt {
        player: "Bob".to_string(),
        phase: "Declare Blockers".to_string(),
        stack_depth: 2,
        action_hint: "Press Space to pass.".to_string(),
    });
    assert_eq!(prio.role, ScreenReaderRole::Alert);
    assert!(prio.description.contains("Stack depth 2."));
}

#[test]
fn reduced_motion_skips_summon_animations_to_zero_ms() {
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    assert_eq!(hud.summon_duration_ms(1_800), 1_800);
    hud.accessibility_mut().reduced_motion = true;
    assert_eq!(hud.summon_duration_ms(1_800), 0);
    assert!(hud.snapshot().reduced_motion_active);
}

#[test]
fn keyboard_focus_ring_wraps_and_supports_direct_id_selection() {
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    assert!(!hud.focus_ring().ring_visible);
    assert_eq!(hud.focus_ring().current_node(), Some("hand"));
    assert_eq!(hud.focus_ring_mut().focus_prev(), Some("perf-hud-toggle"));
    assert!(hud.focus_ring().ring_visible);
    assert_eq!(hud.focus_ring_mut().focus_next(), Some("hand"));
    assert!(hud.focus_ring_mut().focus_by_id("stack"));
    assert_eq!(hud.focus_ring().current_node(), Some("stack"));
    assert!(!hud.focus_ring_mut().focus_by_id("missing-node"));
}

#[test]
fn mobile_hud_clamps_touch_target_to_at_least_48dp() {
    let small = AccessibilitySettings {
        touch_target_dp: 24,
        ..AccessibilitySettings::default()
    };
    let hud = CrossPlatformPerfHud::new(PlatformCapabilities::mobile_vulkan_nominal(), small);
    assert_eq!(
        hud.accessibility().touch_target_dp,
        MOBILE_MIN_TOUCH_TARGET_DP
    );
}

#[test]
fn json_round_trip_for_snapshot_and_controller() {
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    hud.arena_mut().record_alloc(64 * 1024 * 1024);
    let _ = hud.record_frame(FrameSample {
        frame_us: 6_500,
        draw_calls: 950,
        hologram_summons: 8,
        network_rtt_ms: 34,
    });

    let snap_json = hud.snapshot_json().expect("serialize snapshot");
    let decoded_snap: PerfHudSnapshot =
        serde_json::from_str(&snap_json).expect("deserialize snapshot");
    assert_eq!(decoded_snap, hud.snapshot());

    let hud_json = serde_json::to_string(&hud).expect("serialize hud");
    let decoded_hud: CrossPlatformPerfHud =
        serde_json::from_str(&hud_json).expect("deserialize hud");
    assert_eq!(decoded_hud, hud);
}

#[test]
fn showcase_crossplatform_perf_hud_reports_all_three_tiers_and_aaa_contrast() {
    let summary = showcase_crossplatform_perf_hud();
    assert_eq!(summary.desktop_profile.priority_rank, 1);
    assert_eq!(
        summary.desktop_profile.tier,
        RenderQualityTier::DesktopUltraRaytraced
    );
    assert_eq!(summary.browser_profile.priority_rank, 2);
    assert_eq!(
        summary.browser_profile.tier,
        RenderQualityTier::BrowserWebGpu
    );
    assert_eq!(summary.mobile_profile.priority_rank, 3);
    assert_eq!(
        summary.mobile_profile.tier,
        RenderQualityTier::MobileVulkanMetal
    );
    assert_eq!(
        summary.desktop_snapshot.percentiles.sample_count,
        FRAME_WINDOW_LEN
    );
    assert_eq!(summary.mana_pip_count, 6);
    assert!(summary.min_palette_contrast_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
    assert!(
        summary
            .sample_announcement
            .description
            .contains("Astral Conduit")
    );

    let json = serde_json::to_string(&summary).expect("serialize showcase");
    let roundtrip: ef_crossplatform_perf_hud::PerfHudShowcaseSummary =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(roundtrip, summary);
}

#[test]
fn deterministic_snapshot_and_ascii_safe_labels_and_announcements() {
    let s1 = showcase_crossplatform_perf_hud();
    let s2 = showcase_crossplatform_perf_hud();
    assert_eq!(s1, s2);

    let json1 = serde_json::to_string(&s1).expect("serialize first showcase");
    let json2 = serde_json::to_string(&s2).expect("serialize second showcase");
    assert_eq!(json1, json2);
    assert!(json1.is_ascii(), "showcase JSON must be strictly ASCII");

    for tier in RenderQualityTier::ALL {
        assert!(tier.as_str().is_ascii());
    }
    for palette in ColorblindPalette::ALL {
        assert!(palette.as_str().is_ascii());
        for glyph in build_mana_palette(palette) {
            assert!(glyph.letter_badge.is_ascii());
            assert!(glyph.shape_name.is_ascii());
            assert!(glyph.ascii_symbol.is_ascii());
            assert!(glyph.foreground_hex.is_ascii());
            assert!(glyph.background_hex.is_ascii());
        }
    }

    let hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let triggers = [
        NarrationTrigger::CardCast {
            caster: "Stelle".to_string(),
            card_name: "Astral Conduit".to_string(),
            mana_cost: "1WUBRGC".to_string(),
            targets: vec!["Cocolia".to_string()],
        },
        NarrationTrigger::CombatDamage {
            source: "Star Dragon".to_string(),
            target: "Bob".to_string(),
            amount: 7,
            is_commander_damage: true,
        },
        NarrationTrigger::LifeUpdate {
            player: "Alice".to_string(),
            old_life: 20,
            new_life: 16,
        },
        NarrationTrigger::CommanderDamageUpdate {
            victim: "Bob".to_string(),
            commander_owner: "Alice".to_string(),
            commander_name: "Astral Regent".to_string(),
            total_damage: 21,
        },
        NarrationTrigger::PriorityPrompt {
            player: "Bob".to_string(),
            phase: "Declare Blockers".to_string(),
            stack_depth: 2,
            action_hint: "Press Space to pass.".to_string(),
        },
    ];
    for trigger in &triggers {
        let ann = hud.narrate(trigger);
        assert!(ann.label.is_ascii(), "label not ASCII: {}", ann.label);
        assert!(
            ann.description.is_ascii(),
            "description not ASCII: {}",
            ann.description
        );
    }

    let mut snap_hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
    snap_hud.arena_mut().record_alloc(32 * 1024 * 1024);
    let _ = snap_hud.record_frame(FrameSample {
        frame_us: 12_345,
        draw_calls: 420,
        hologram_summons: 3,
        network_rtt_ms: 28,
    });
    let snap_a = snap_hud.snapshot_json().expect("first snapshot json");
    let snap_b = snap_hud.snapshot_json().expect("second snapshot json");
    assert_eq!(snap_a, snap_b);
    assert!(snap_a.is_ascii(), "snapshot JSON must be strictly ASCII");
}

#[test]
fn frame_profiler_cache_footprint_and_alarm_flag_size() {
    assert!(std::mem::size_of::<FrameProfiler>() <= 4_096);
    assert_eq!(std::mem::size_of::<FrameBudgetAlarmFlags>(), 2);
}

#[test]
fn frame_profiler_incremental_sorted_matches_exact_sort_under_churn() {
    let mut profiler = FrameProfiler::new(FRAME_WINDOW_LEN);
    let mut oracle: std::collections::VecDeque<u64> =
        std::collections::VecDeque::with_capacity(FRAME_WINDOW_LEN);

    // Deterministic xorshift64 stream with deliberate duplicates.
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    for step in 0..1_200_u32 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let frame_us = if step % 9 == 0 {
            8_333
        } else {
            1_000 + (state % 40_000)
        };
        profiler.push(FrameSample {
            frame_us,
            draw_calls: step % 500,
            hologram_summons: step % 8,
            network_rtt_ms: 20,
        });
        if oracle.len() == FRAME_WINDOW_LEN {
            let _ = oracle.pop_front();
        }
        oracle.push_back(frame_us);

        let mut expected: Vec<u64> = oracle.iter().copied().collect();
        expected.sort_unstable();
        assert_eq!(profiler.as_sorted_us_slice(), expected.as_slice());

        let pct = profiler.percentiles();
        assert_eq!(pct.sample_count, expected.len());
        assert_eq!(pct.min_frame_us, expected[0]);
        assert_eq!(pct.max_frame_us, expected[expected.len() - 1]);
        assert_eq!(pct.p50_frame_us, nearest_rank_percentile(&expected, 50));
        assert_eq!(pct.p95_frame_us, nearest_rank_percentile(&expected, 95));
        assert_eq!(pct.p99_frame_us, nearest_rank_percentile(&expected, 99));
        let sum: u128 = expected.iter().map(|&v| u128::from(v)).sum();
        assert_eq!(pct.avg_frame_us, (sum / expected.len() as u128) as u64);
    }

    profiler.clear();
    assert!(profiler.is_empty());
    assert_eq!(profiler.percentiles().sample_count, 0);
}

#[test]
fn frame_profiler_clamps_capacity_and_compares_logical_fifo_order() {
    let min_prof = FrameProfiler::new(0);
    assert_eq!(min_prof.capacity(), 1);
    let max_prof = FrameProfiler::new(10_000);
    assert_eq!(max_prof.capacity(), FRAME_WINDOW_LEN);

    let mut rotated = FrameProfiler::new(3);
    for us in [10_u64, 20, 30, 40, 50] {
        rotated.push(FrameSample {
            frame_us: us,
            draw_calls: 1,
            hologram_summons: 0,
            network_rtt_ms: 5,
        });
    }
    let mut fresh = FrameProfiler::new(3);
    for us in [30_u64, 40, 50] {
        fresh.push(FrameSample {
            frame_us: us,
            draw_calls: 1,
            hologram_summons: 0,
            network_rtt_ms: 5,
        });
    }
    assert_eq!(rotated, fresh);

    // Reverse JSON key order must deserialize identically.
    let reordered = r#"{"samples":[{"frame_us":30,"draw_calls":1,"hologram_summons":0,"network_rtt_ms":5},{"frame_us":40,"draw_calls":1,"hologram_summons":0,"network_rtt_ms":5},{"frame_us":50,"draw_calls":1,"hologram_summons":0,"network_rtt_ms":5}],"window_capacity":3}"#;
    let decoded: FrameProfiler = serde_json::from_str(reordered).expect("deserialize reordered");
    assert_eq!(decoded, fresh);
}

#[test]
fn platform_budget_alarm_flags_cover_desktop_webgpu_webgl2_and_mobile() {
    let mut desktop = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let _ = desktop.record_frame(FrameSample {
        frame_us: 9_000,
        draw_calls: 500,
        hologram_summons: 4,
        network_rtt_ms: 15,
    });
    assert!(
        desktop
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::DESKTOP_RTX_BUDGET_BREACH)
    );
    assert!(
        desktop
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::FRAME_P95_BREACH)
    );
    assert!(desktop.alarm_flags().any_platform_budget_breach());

    let mut webgpu =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
    let _ = webgpu.record_frame(FrameSample {
        frame_us: 20_000,
        draw_calls: 300,
        hologram_summons: 2,
        network_rtt_ms: 25,
    });
    assert!(
        webgpu
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::BROWSER_WEBGPU_BUDGET_BREACH)
    );

    let mut webgl2 = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::BrowserWasm {
        webgpu_available: false,
        webgl2_available: true,
        coop_coep_isolated: false,
        wasm_heap_limit_mb: 192,
    });
    let _ = webgl2.record_frame(FrameSample {
        frame_us: 40_000,
        draw_calls: 100,
        hologram_summons: 1,
        network_rtt_ms: 30,
    });
    assert!(
        webgl2
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::BROWSER_WEBGL2_BUDGET_BREACH)
    );

    let mut mobile =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::mobile_vulkan_nominal());
    let _ = mobile.record_frame(FrameSample {
        frame_us: 22_000,
        draw_calls: 200,
        hologram_summons: 2,
        network_rtt_ms: 40,
    });
    assert!(
        mobile
            .alarm_flags()
            .contains(FrameBudgetAlarmFlags::MOBILE_BUDGET_BREACH)
    );

    // Snapshot alarm flags match cached hot-path flags.
    assert_eq!(mobile.snapshot().alarm_flags, mobile.alarm_flags());
}

#[test]
fn hot_path_record_frame_throughput_sanity() {
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let started = std::time::Instant::now();
    for i in 0..20_000_u64 {
        let _ = hud.record_frame(FrameSample {
            frame_us: 5_500 + (i % 2_000),
            draw_calls: 900,
            hologram_summons: 6,
            network_rtt_ms: 18,
        });
    }
    let elapsed = started.elapsed();
    assert!(hud.alarm_flags().is_empty());
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "20k record_frame calls exceeded generous debug ceiling: {elapsed:?}"
    );
}
