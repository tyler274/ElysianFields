use ef_crossplatform_perf_hud::negotiator::PlatformTarget;
use ef_crossplatform_perf_hud::vram_estimator_and_frametime_budget_bounds::{
    DESKTOP_VRAM_BUDGET_MB, FPS_60_BUDGET_US, FPS_120_BUDGET_US, FPS_144_BUDGET_US,
    FrametimeBudgetVerdict, FrametimeTarget, MOBILE_VRAM_BUDGET_MB,
    VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT, VramHeadroomTier, VramSettingEstimateInput,
    WASM_VRAM_BUDGET_MB, apply_zero_restart_preset_pure, estimate_vram_budget_pure,
    evaluate_p95_frametime_pure, highest_sustainable_fps_target_pure,
};

#[test]
fn vram_estimator_conserves_components_and_classifies_headroom_tiers() {
    assert_eq!(VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT, 2);

    let desktop_ultra =
        apply_zero_restart_preset_pure(PlatformTarget::Desktop, 3, true, true, true);
    assert_eq!(desktop_ultra.budget_mb, DESKTOP_VRAM_BUDGET_MB);
    assert_eq!(desktop_ultra.total_estimated_mb, 2_560 + 2_048 + 512 + 384);
    assert_eq!(desktop_ultra.tier, VramHeadroomTier::Safe);
    assert!(desktop_ultra.headroom_mb > 0);

    let wasm_high_solari =
        apply_zero_restart_preset_pure(PlatformTarget::BrowserWasm, 2, true, true, true);
    assert_eq!(wasm_high_solari.budget_mb, WASM_VRAM_BUDGET_MB);
    assert_eq!(wasm_high_solari.tier, VramHeadroomTier::OverBudget);
    assert_eq!(wasm_high_solari.headroom_mb, 0);

    let mobile_warn = estimate_vram_budget_pure(
        PlatformTarget::Mobile,
        VramSettingEstimateInput {
            textures_mb: 1_200,
            solari_tlas_mb: 0,
            hosiery_hair_mb: 256,
            weather_rt_mb: 180,
        },
    );
    assert_eq!(mobile_warn.budget_mb, MOBILE_VRAM_BUDGET_MB);
    assert_eq!(mobile_warn.tier, VramHeadroomTier::Warn);
    assert!(mobile_warn.usage_pct >= 85 && mobile_warn.usage_pct < 95);
}

#[test]
fn frametime_p95_checks_60_120_and_144_fps_budgets() {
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

    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps144, 5_000),
        (FrametimeBudgetVerdict::OnTarget, 0)
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps120, 7_500),
        (FrametimeBudgetVerdict::NearBudget, 0)
    );
    assert_eq!(
        evaluate_p95_frametime_pure(FrametimeTarget::Fps60, 17_000),
        (FrametimeBudgetVerdict::OverBudget, 333)
    );
}
