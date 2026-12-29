//! G141 regression tests pinning platform VRAM ceilings, preset component sums,
//! watermark boundaries, and overflow safety in `ef-crossplatform-perf-hud`.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::negotiator::{
    ARENA_WATERMARK_CRITICAL_PCT, ARENA_WATERMARK_HIGH_PCT, PlatformTarget,
};
use ef_crossplatform_perf_hud::vram_estimator_and_frametime_budget_bounds::{
    DESKTOP_VRAM_BUDGET_MB, MOBILE_VRAM_BUDGET_MB, VramHeadroomTier, VramSettingEstimateInput,
    WASM_VRAM_BUDGET_MB, apply_zero_restart_preset_pure, estimate_vram_budget_pure,
    platform_vram_budget_mb_pure,
};

#[test]
fn model_c_platform_ceilings_and_preset_totals() {
    assert_eq!(DESKTOP_VRAM_BUDGET_MB, 8_192);
    assert_eq!(WASM_VRAM_BUDGET_MB, 1_024);
    assert_eq!(MOBILE_VRAM_BUDGET_MB, 1_848);
    assert_eq!(ARENA_WATERMARK_HIGH_PCT, 85);
    assert_eq!(ARENA_WATERMARK_CRITICAL_PCT, 95);

    assert_eq!(platform_vram_budget_mb_pure(PlatformTarget::Desktop), 8_192);
    assert_eq!(
        platform_vram_budget_mb_pure(PlatformTarget::BrowserWasm),
        1_024
    );
    assert_eq!(platform_vram_budget_mb_pure(PlatformTarget::Mobile), 1_848);

    let expected_totals = [
        (0_u8, 688_u64),
        (1, 1_376),
        (2, 2_752),
        (3, 5_504),
        (9, 5_504),
    ];
    for (tier_idx, expected_total) in expected_totals {
        let est =
            apply_zero_restart_preset_pure(PlatformTarget::Desktop, tier_idx, true, true, true);
        assert_eq!(est.total_estimated_mb, expected_total);
        assert_eq!(est.tier, VramHeadroomTier::Safe);
    }

    // Medium preset with all toggles ON (1_376 MiB) exceeds WASM 1_024 MiB ceiling.
    let wasm_med = apply_zero_restart_preset_pure(PlatformTarget::BrowserWasm, 1, true, true, true);
    assert_eq!(wasm_med.total_estimated_mb, 1_376);
    assert_eq!(wasm_med.tier, VramHeadroomTier::OverBudget);
    assert_eq!(wasm_med.headroom_mb, 0);
}

#[test]
fn model_c_watermark_boundaries_and_max_u32_overflow_safety() {
    // On Mobile (1_848 MiB), exact 1_848 MiB matches ShellQualityTier::Balanced60
    // and triggers OverBudget because usage_pct == 100 >= 95.
    let mobile_exact = estimate_vram_budget_pure(
        PlatformTarget::Mobile,
        VramSettingEstimateInput {
            textures_mb: 1_848,
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(mobile_exact.usage_pct, 100);
    assert_eq!(mobile_exact.headroom_mb, 0);
    assert_eq!(mobile_exact.tier, VramHeadroomTier::OverBudget);

    // On Desktop (8_192 MiB): floor(x*100/8192) -> 84%, 85%, 94%, 95%.
    let safe = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 6_963, // 6963 * 100 / 8192 = 84
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(safe.usage_pct, 84);
    assert_eq!(safe.tier, VramHeadroomTier::Safe);

    let warn_low = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 6_964, // 6964 * 100 / 8192 = 85
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(warn_low.usage_pct, 85);
    assert_eq!(warn_low.tier, VramHeadroomTier::Warn);

    let warn_high = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 7_782, // 7782 * 100 / 8192 = 94
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(warn_high.usage_pct, 94);
    assert_eq!(warn_high.tier, VramHeadroomTier::Warn);

    let crit = estimate_vram_budget_pure(
        PlatformTarget::Desktop,
        VramSettingEstimateInput {
            textures_mb: 7_783, // 7783 * 100 / 8192 = 95
            solari_tlas_mb: 0,
            hosiery_hair_mb: 0,
            weather_rt_mb: 0,
        },
    );
    assert_eq!(crit.usage_pct, 95);
    assert_eq!(crit.tier, VramHeadroomTier::OverBudget);

    // Four u32::MAX buckets sum cleanly in u64 with zero overflow.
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
}
