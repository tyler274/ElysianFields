#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    CANONICAL_PERF_HUD_VRAM_TIERS, ColorblindPalette, CrossPlatformPerfHud, FPS_60_BUDGET_US,
    FPS_120_BUDGET_US, FPS_144_BUDGET_US, FrameProfiler, FrameSample, FrametimeBudgetVerdict,
    FrametimeTarget, GpuArenaTelemetry, ManaColor, PlatformCapabilities, PlatformTarget,
    VramHeadroomTier, VramSettingEstimateInput, WCAG_AAA_MIN_CONTRAST_X100, build_mana_palette,
    classify_usage_against_budget_pure, compute_wcag_contrast_ratio_x100,
    estimate_vram_budget_pure, evaluate_p95_frametime_pure, highest_sustainable_fps_target_pure,
    summarize_vram_bands_across_tiers,
};

#[test]
fn frame_profiler_and_gpu_arena_stay_exact_under_extreme_values() {
    let mut clamped = FrameProfiler::new(0);
    assert_eq!(clamped.percentiles().sample_count, 0);
    clamped.push(FrameSample {
        frame_us: u64::MAX,
        draw_calls: u32::MAX,
        hologram_summons: u32::MAX,
        network_rtt_ms: u32::MAX,
    });
    clamped.push(FrameSample {
        frame_us: 100,
        draw_calls: 1,
        hologram_summons: 0,
        network_rtt_ms: 0,
    });
    assert_eq!(clamped.percentiles().sample_count, 1);

    let mut profiler = FrameProfiler::new(2);
    profiler.push(FrameSample {
        frame_us: u64::MAX,
        draw_calls: u32::MAX,
        hologram_summons: u32::MAX,
        network_rtt_ms: u32::MAX,
    });
    profiler.push(FrameSample {
        frame_us: u64::MAX,
        draw_calls: 1,
        hologram_summons: 0,
        network_rtt_ms: 0,
    });
    let pct = profiler.percentiles();
    assert_eq!(pct.sample_count, 2);
    assert_eq!(pct.avg_frame_us, u64::MAX);
    assert_eq!(pct.p95_frame_us, u64::MAX);

    let mut arena = GpuArenaTelemetry::new(0);
    arena.record_alloc(128);
    assert_eq!(arena.usage_pct(), 100);
    assert!(!arena.record_free(512));
    assert_eq!(arena.snapshot().live_bytes, 128);
    assert!(arena.record_free(128));
    assert_eq!(arena.snapshot().live_bytes, 0);
    assert!(arena.zero_leak_assert().is_ok());

    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    hud.arena_mut().record_alloc(64);
    assert!(hud.zero_leak_assert().is_err());
    hud.arena_mut().record_free(64);
    assert!(hud.zero_leak_assert().is_ok());
}

#[test]
fn vram_estimator_and_frametime_budgets_saturate_safely() {
    let zero_budget = classify_usage_against_budget_pure(100, 0);
    assert_eq!(zero_budget.0, 100);
    assert_eq!(zero_budget.1, 0);
    assert_eq!(zero_budget.2, VramHeadroomTier::OverBudget);

    let huge = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: u32::MAX,
            solari_tlas_mb: u32::MAX,
            hosiery_hair_mb: u32::MAX,
            weather_rt_mb: u32::MAX,
        },
    );
    assert_eq!(huge.usage_pct, 100);
    assert_eq!(huge.headroom_mb, 0);
    assert_eq!(huge.tier, VramHeadroomTier::OverBudget);

    let summaries = summarize_vram_bands_across_tiers(2_048);
    assert_eq!(summaries.len(), CANONICAL_PERF_HUD_VRAM_TIERS.len());
    assert_eq!(summaries[0].tier, VramHeadroomTier::OverBudget);
    assert_eq!(summaries[6].tier, VramHeadroomTier::Safe);

    assert!(highest_sustainable_fps_target_pure(FPS_144_BUDGET_US).is_some());
    assert!(highest_sustainable_fps_target_pure(FPS_120_BUDGET_US).is_some());
    assert!(highest_sustainable_fps_target_pure(FPS_60_BUDGET_US).is_some());
    let (verdict, excess) = evaluate_p95_frametime_pure(FrametimeTarget::Fps60, u64::MAX);
    assert_eq!(verdict, FrametimeBudgetVerdict::OverBudget);
    assert!(excess > 0);
}

#[test]
fn accessibility_wcag_contrast_ratios_are_finite_and_aaa_compliant() {
    assert!(compute_wcag_contrast_ratio_x100("invalid", "#000000").is_none());
    assert!(compute_wcag_contrast_ratio_x100("#ZZZZZZ", "#000000").is_none());
    for palette in ColorblindPalette::ALL {
        let glyphs = build_mana_palette(palette);
        assert_eq!(glyphs.len(), ManaColor::ALL.len());
        for glyph in glyphs {
            assert!(glyph.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
            assert!(glyph.contrast_ratio_x100 <= 2100);
        }
    }
}
