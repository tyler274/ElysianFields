#![forbid(unsafe_code)]

use ef_playable_shell::{
    CANONICAL_VRAM_TIER_SPECS, LiveShellSettings, ShellQualityTier, VramBudgetStatus,
    build_shell_vram_hud_snapshot, summarize_live_settings_vram_bands,
};

#[test]
fn shell_vram_hud_snapshot_wires_all_seven_tiers_deterministically() {
    let settings = LiveShellSettings {
        quality_tier: ShellQualityTier::Balanced60,
        vram_budget_mib: 4_096,
        ..LiveShellSettings::default()
    };

    let s1 = build_shell_vram_hud_snapshot(&settings);
    let s2 = build_shell_vram_hud_snapshot(&settings);
    assert_eq!(s1, s2);
    assert_eq!(s1.digest_hex.len(), 16);
    assert_eq!(s1.tier_bands, summarize_live_settings_vram_bands(&settings));
    assert_eq!(s1.tier_bands.len(), CANONICAL_VRAM_TIER_SPECS.len());

    for (row, spec) in s1.tier_bands.iter().zip(CANONICAL_VRAM_TIER_SPECS.iter()) {
        assert_eq!(row.tier_label, spec.0);
        assert_eq!(row.total_mib, spec.1);
        assert_eq!(row.usable_budget_mib, spec.2);
    }

    // Balanced60 fits Green on 4 GiB mobile SoC (1848 <= 80% of 3687),
    // and Amber on 2 GiB mobile WebGPU (1848 > 1844 -> RedOverBudget).
    assert_eq!(s1.tier_bands[0].status, VramBudgetStatus::RedOverBudget);
    assert_eq!(s1.tier_bands[1].status, VramBudgetStatus::Green);
    assert_eq!(s1.min_green_tier_label, Some("mobile_soc_4gib"));
}

#[test]
fn shell_vram_hud_snapshot_handles_zero_budget_and_cinematic_preset() {
    let zero_budget = LiveShellSettings {
        quality_tier: ShellQualityTier::CinematicFullRt,
        vram_budget_mib: 0,
        ..LiveShellSettings::default()
    };
    let snap = build_shell_vram_hud_snapshot(&zero_budget);
    assert_eq!(snap.configured_status, VramBudgetStatus::RedOverBudget);
    assert_eq!(snap.tier_bands[6].status, VramBudgetStatus::Green);
    assert!(snap.min_green_tier_label.is_some());
    assert!(snap.digest_hex.is_ascii());
}
