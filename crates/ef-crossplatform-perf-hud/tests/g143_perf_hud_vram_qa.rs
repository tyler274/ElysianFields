#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    CANONICAL_PERF_HUD_VRAM_TIERS, FPS_60_BUDGET_US, FPS_120_BUDGET_US, FPS_144_BUDGET_US,
    PlatformTarget, VramHeadroomTier, VramSettingEstimateInput, apply_zero_restart_preset_pure,
    classify_usage_against_budget_pure, estimate_vram_budget_pure,
    summarize_vram_bands_across_tiers,
};

#[test]
fn seven_tier_vram_estimation_and_zero_restart_presets_stay_bounded() {
    assert_eq!(CANONICAL_PERF_HUD_VRAM_TIERS.len(), 7);
    let mut prev_total = 0u32;
    for &(label, total_mib, usable_mib) in &CANONICAL_PERF_HUD_VRAM_TIERS {
        assert!(label.is_ascii());
        assert!(total_mib > prev_total);
        assert!(usable_mib <= total_mib);
        prev_total = total_mib;
    }

    assert_eq!(
        classify_usage_against_budget_pure(500, 0),
        (100, 0, VramHeadroomTier::OverBudget)
    );

    let max_est = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: u32::MAX,
            solari_tlas_mb: u32::MAX,
            hosiery_hair_mb: u32::MAX,
            weather_rt_mb: u32::MAX,
        },
    );
    assert_eq!(max_est.usage_pct, 100);
    assert_eq!(max_est.headroom_mb, 0);
    assert_eq!(max_est.tier, VramHeadroomTier::OverBudget);

    let bands = summarize_vram_bands_across_tiers(4_096);
    assert_eq!(bands.len(), 7);
    assert_eq!(bands[0].tier, VramHeadroomTier::OverBudget);
    assert_eq!(bands[6].tier, VramHeadroomTier::Safe);
    for b in bands {
        assert!(b.usage_pct <= 100);
    }
}

#[test]
fn p95_frametime_targets_and_presets_preserve_monotonic_ordering() {
    const {
        assert!(FPS_144_BUDGET_US < FPS_120_BUDGET_US);
        assert!(FPS_120_BUDGET_US < FPS_60_BUDGET_US);
    }

    let mut prev_mb = 0u64;
    for tier in 0..=3u8 {
        let on = apply_zero_restart_preset_pure(PlatformTarget::Desktop, tier, true, true, true);
        let off =
            apply_zero_restart_preset_pure(PlatformTarget::Desktop, tier, false, false, false);
        assert!(on.total_estimated_mb >= prev_mb);
        assert!(off.total_estimated_mb <= on.total_estimated_mb);
        prev_mb = on.total_estimated_mb;
    }
}
