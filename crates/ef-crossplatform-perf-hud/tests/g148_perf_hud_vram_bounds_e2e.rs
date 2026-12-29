//! Clean-room E2E tests for cross-platform perf HUD VRAM/FPS telemetry bounds
//! and deterministic snapshot JSON serialization.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    CrossPlatformPerfHud, FPS_60_BUDGET_US, FPS_120_BUDGET_US, FPS_144_BUDGET_US, FrameProfiler,
    FrameSample, FrametimeBudgetVerdict, FrametimeTarget, PlatformCapabilities, PlatformTarget,
    VramHeadroomTier, VramSettingEstimateInput, classify_usage_against_budget_pure,
    estimate_vram_budget_pure, evaluate_p95_frametime_pure,
};

#[test]
fn g148_perf_hud_snapshot_determinism_and_arena_bounds() {
    let mut hud_a = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let mut hud_b = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let mut prof_a = FrameProfiler::new(8);
    let mut prof_b = FrameProfiler::new(8);

    for us in [6_200u64, 7_100, 8_400, 12_900, 16_000] {
        let sample = FrameSample {
            frame_us: us,
            draw_calls: 420,
            hologram_summons: 3,
            network_rtt_ms: 28,
        };
        let _ = hud_a.record_frame(sample);
        let _ = hud_b.record_frame(sample);
        prof_a.push(sample);
        prof_b.push(sample);
    }

    hud_a.arena_mut().record_alloc(1_024);
    hud_b.arena_mut().record_alloc(1_024);
    assert!(hud_a.zero_leak_assert().is_err());
    assert!(hud_a.arena_mut().record_free(1_024));
    assert!(hud_b.arena_mut().record_free(1_024));
    assert!(hud_a.zero_leak_assert().is_ok());

    let snap_a = serde_json::to_string(&prof_a.percentiles()).expect("serialize pct");
    let snap_b = serde_json::to_string(&prof_b.percentiles()).expect("serialize pct");
    assert_eq!(snap_a, snap_b);
    assert!(snap_a.is_ascii());

    let arena_a = serde_json::to_string(&hud_a.arena().snapshot()).expect("serialize arena");
    let arena_b = serde_json::to_string(&hud_b.arena().snapshot()).expect("serialize arena");
    assert_eq!(arena_a, arena_b);
    assert!(arena_a.is_ascii());
}

#[test]
fn g148_vram_budget_and_frametime_verdict_boundaries() {
    // Zero and saturated budgets never divide by zero or overflow.
    assert_eq!(
        classify_usage_against_budget_pure(0, 0),
        (100, 0, VramHeadroomTier::OverBudget)
    );
    assert_eq!(
        classify_usage_against_budget_pure(u64::MAX, 8_192),
        (100, 0, VramHeadroomTier::OverBudget)
    );

    let low = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 512,
            solari_tlas_mb: 128,
            hosiery_hair_mb: 64,
            weather_rt_mb: 64,
        },
    );
    let high = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 4_096,
            solari_tlas_mb: 2_048,
            hosiery_hair_mb: 512,
            weather_rt_mb: 512,
        },
    );
    assert!(high.usage_pct >= low.usage_pct);
    assert!(high.headroom_mb <= low.headroom_mb);

    // Exact frametime budget thresholds (OnTarget < 85%, NearBudget 85..=100%, OverBudget > 100%).
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps144, FPS_144_BUDGET_US / 2).0,
        FrametimeBudgetVerdict::OnTarget
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps144, FPS_144_BUDGET_US).0,
        FrametimeBudgetVerdict::NearBudget
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps144, FPS_144_BUDGET_US + 1).0,
        FrametimeBudgetVerdict::OverBudget
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps120, FPS_120_BUDGET_US).0,
        FrametimeBudgetVerdict::NearBudget
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps60, FPS_60_BUDGET_US).0,
        FrametimeBudgetVerdict::NearBudget
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps60, FPS_60_BUDGET_US + 1).0,
        FrametimeBudgetVerdict::OverBudget
    );
}
