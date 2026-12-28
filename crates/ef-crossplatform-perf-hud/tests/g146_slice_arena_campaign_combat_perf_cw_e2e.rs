//! G146 E2E coverage for `ef-crossplatform-perf-hud`: VRAM headroom estimator,
//! p95 frame-time budget verdict, and finite luminance bounds.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    DESKTOP_VRAM_BUDGET_MB, FrameProfiler, FrameSample, FrametimeBudgetVerdict, FrametimeTarget,
    PlatformTarget, VramSettingEstimateInput, estimate_vram_budget_pure,
    evaluate_p95_frametime_pure, relative_luminance,
};

#[test]
fn perf_hud_vram_and_frametime_bounds_never_overflow() {
    let input = VramSettingEstimateInput {
        textures_mb: u32::MAX,
        solari_tlas_mb: u32::MAX,
        hosiery_hair_mb: u32::MAX,
        weather_rt_mb: u32::MAX,
    };
    let est = estimate_vram_budget_pure(PlatformTarget::Desktop, input);
    assert_eq!(est.budget_mb, DESKTOP_VRAM_BUDGET_MB);
    assert!(est.total_estimated_mb >= u64::from(est.budget_mb));

    let (verdict, _budget_us) = evaluate_p95_frametime_pure(FrametimeTarget::Fps120, u64::MAX);
    assert_eq!(verdict, FrametimeBudgetVerdict::OverBudget);

    let mut profiler = FrameProfiler::default();
    profiler.push(FrameSample {
        frame_us: 8_000,
        draw_calls: 64,
        hologram_summons: 2,
        network_rtt_ms: 20,
    });
    assert!(profiler.percentiles().p95_frame_us <= 8_000);
    assert!(relative_luminance(0, 0, 0).is_finite());
    assert!(relative_luminance(255, 255, 255).is_finite());
}
