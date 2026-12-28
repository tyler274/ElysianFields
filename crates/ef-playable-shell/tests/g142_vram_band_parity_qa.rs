//! G142.21 regression tests verifying `ef-playable-shell` VRAM band summaries
//! align with all 7 canonical `GpuVramTier::ALL` nominal and 10%-reserved budgets.

#![forbid(unsafe_code)]

use ef_playable_shell::{
    CANONICAL_VRAM_TIER_SPECS, ShellQualityTier, VramBudgetStatus, classify_vram_budget,
    summarize_preset_vram_bands,
};

#[test]
fn canonical_tier_specs_match_ten_percent_reserve_formula_and_ascend() {
    let mut prev_total = 0_u32;
    let mut prev_usable = 0_u32;
    for &(label, total, usable) in &CANONICAL_VRAM_TIER_SPECS {
        assert!(!label.is_empty() && label.is_ascii());
        let expected_usable = total - ((u64::from(total) * 1_000) / 10_000) as u32;
        assert_eq!(usable, expected_usable, "reserve mismatch for {label}");
        assert!(total > prev_total);
        assert!(usable > prev_usable);
        prev_total = total;
        prev_usable = usable;
    }
    assert_eq!(CANONICAL_VRAM_TIER_SPECS.len(), 7);
}

#[test]
fn preset_vram_band_summaries_classify_all_tiers_consistently() {
    let low = summarize_preset_vram_bands(ShellQualityTier::Low4GbMobile);
    assert!(low.iter().all(|row| row.status == VramBudgetStatus::Green));

    // Balanced60 (1_848 MiB) exceeds MobileWebGpu usable (1_844 MiB) by 4 MiB,
    // fits comfortably on MobileSoc4GiB (3_687 MiB).
    let balanced = summarize_preset_vram_bands(ShellQualityTier::Balanced60);
    assert_eq!(balanced[0].tier_label, "mobile_webgpu");
    assert_eq!(balanced[0].status, VramBudgetStatus::RedOverBudget);
    assert_eq!(balanced[1].tier_label, "mobile_soc_4gib");
    assert_eq!(balanced[1].status, VramBudgetStatus::Green);

    // CinematicFullRt (13_006 MiB): Red through 12G, Amber on 16G, Green on 24G.
    let cinematic = summarize_preset_vram_bands(ShellQualityTier::CinematicFullRt);
    assert_eq!(cinematic[0].status, VramBudgetStatus::RedOverBudget);
    assert_eq!(cinematic[4].tier_label, "discrete_12gib");
    assert_eq!(cinematic[4].status, VramBudgetStatus::RedOverBudget);
    assert_eq!(cinematic[5].tier_label, "discrete_16gib");
    assert_eq!(cinematic[5].status, VramBudgetStatus::Amber);
    assert_eq!(cinematic[6].tier_label, "discrete_24gib_rtx4090");
    assert_eq!(cinematic[6].status, VramBudgetStatus::Green);

    // Verify helper matches direct classify_vram_budget on every preset/tier pair.
    for preset in [
        ShellQualityTier::Low4GbMobile,
        ShellQualityTier::Balanced60,
        ShellQualityTier::HighDesktop,
        ShellQualityTier::Ultra,
        ShellQualityTier::CinematicFullRt,
    ] {
        for row in summarize_preset_vram_bands(preset) {
            assert_eq!(row.estimated_mib, preset.estimated_vram_mib());
            assert_eq!(
                row.status,
                classify_vram_budget(row.estimated_mib, row.usable_budget_mib)
            );
        }
    }
}
