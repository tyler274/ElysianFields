//! G142.21 regression tests verifying `ef-crossplatform-perf-hud` VRAM band
//! summaries align with all 7 canonical `GpuVramTier::ALL` nominal and
//! 10%-reserved budgets while preserving platform watermark helpers.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{
    CANONICAL_PERF_HUD_VRAM_TIERS, PlatformTarget, VramHeadroomTier, VramSettingEstimateInput,
    classify_usage_against_budget_pure, estimate_vram_budget_pure, platform_vram_budget_mb_pure,
    summarize_vram_bands_across_tiers,
};

#[test]
fn canonical_perf_hud_tiers_match_ten_percent_reserve_formula_and_ascend() {
    let mut prev_total = 0_u32;
    let mut prev_usable = 0_u32;
    for &(label, total, usable) in &CANONICAL_PERF_HUD_VRAM_TIERS {
        assert!(!label.is_empty() && label.is_ascii());
        let expected_usable = total - ((u64::from(total) * 1_000) / 10_000) as u32;
        assert_eq!(usable, expected_usable, "reserve mismatch for {label}");
        assert!(total > prev_total);
        assert!(usable > prev_usable);
        prev_total = total;
        prev_usable = usable;
    }
    assert_eq!(CANONICAL_PERF_HUD_VRAM_TIERS.len(), 7);
}

#[test]
fn vram_band_summaries_match_neural_pt_and_cinematic_footprints() {
    // Full neural PT + audio + base = 4_864 MiB.
    let neural = summarize_vram_bands_across_tiers(4_864);
    assert_eq!(neural[0].tier, VramHeadroomTier::OverBudget); // 2G
    assert_eq!(neural[1].tier, VramHeadroomTier::OverBudget); // 4G
    assert_eq!(neural[2].tier_label, "laptop_6gib");
    assert_eq!(neural[2].usage_pct, 87);
    assert_eq!(neural[2].tier, VramHeadroomTier::Warn);
    assert_eq!(neural[3].tier_label, "discrete_8gib");
    assert_eq!(neural[3].tier, VramHeadroomTier::Safe);
    assert_eq!(neural[6].tier, VramHeadroomTier::Safe);

    // CinematicFullRt = 13_006 MiB: OverBudget through 12G, Warn on 16G, Safe on 24G.
    let cinematic = summarize_vram_bands_across_tiers(13_006);
    assert_eq!(cinematic[4].tier_label, "discrete_12gib");
    assert_eq!(cinematic[4].tier, VramHeadroomTier::OverBudget);
    assert_eq!(cinematic[5].tier_label, "discrete_16gib");
    assert_eq!(cinematic[5].usage_pct, 88);
    assert_eq!(cinematic[5].tier, VramHeadroomTier::Warn);
    assert_eq!(cinematic[6].tier_label, "discrete_24gib_rtx4090");
    assert_eq!(cinematic[6].usage_pct, 58);
    assert_eq!(cinematic[6].tier, VramHeadroomTier::Safe);

    // u64::MAX saturates cleanly across every tier.
    for row in summarize_vram_bands_across_tiers(u64::MAX) {
        assert_eq!(row.usage_pct, 100);
        assert_eq!(row.headroom_mb, 0);
        assert_eq!(row.tier, VramHeadroomTier::OverBudget);
    }

    // Shared helper matches estimate_vram_budget_pure across all PlatformTargets.
    let input = VramSettingEstimateInput {
        textures_mb: 1_200,
        solari_tlas_mb: 400,
        hosiery_hair_mb: 120,
        weather_rt_mb: 80,
    };
    for target in [
        PlatformTarget::Desktop,
        PlatformTarget::BrowserWasm,
        PlatformTarget::Mobile,
    ] {
        let est = estimate_vram_budget_pure(target, input);
        let (pct, headroom, tier) = classify_usage_against_budget_pure(
            est.total_estimated_mb,
            platform_vram_budget_mb_pure(target),
        );
        assert_eq!(
            (pct, headroom, tier),
            (est.usage_pct, est.headroom_mb, est.tier)
        );
    }
}
