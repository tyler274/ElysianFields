#![forbid(unsafe_code)]
//! Audit QA tests for `ef-playable-shell` 7-tier VRAM parity, zero-restart
//! hot-swap invariants, and reduced-motion/accessibility clamping.

use ef_playable_shell::{
    A11yInputMode, CANONICAL_VRAM_TIER_SPECS, LiveShellSettings, ShellQualityTier,
    VramBudgetStatus, apply_live_settings_hotswap, build_shell_vram_hud_snapshot,
    classify_vram_budget, effective_transition_ms, summarize_preset_vram_bands,
};

#[test]
fn canonical_seven_tier_specs_match_ten_percent_reserve_and_zero_restarts() {
    assert_eq!(CANONICAL_VRAM_TIER_SPECS.len(), 7);
    let expected_totals = [2_048u32, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    for (spec, expected_total) in CANONICAL_VRAM_TIER_SPECS.iter().zip(expected_totals) {
        assert_eq!(spec.1, expected_total);
        let expected_usable =
            expected_total - ((u64::from(expected_total) * 1_000) / 10_000) as u32;
        assert_eq!(spec.2, expected_usable, "usable mismatch for {}", spec.0);
    }

    assert_eq!(
        classify_vram_budget(1, 0),
        VramBudgetStatus::RedOverBudget,
        "zero budget must fail closed"
    );

    let settings = LiveShellSettings {
        quality_tier: ShellQualityTier::CinematicFullRt,
        vram_budget_mib: 8_192,
        reduced_motion: true,
        skip_transitions_0ms: false,
        headphone_binaural_hrtf: true,
        decklists_visible: false,
        input_mode: A11yInputMode::Keyboard,
    };
    let (applied, receipt) = apply_live_settings_hotswap(settings);
    assert_eq!(applied, settings);
    assert_eq!(receipt.restarts_required, 0);
    assert_eq!(receipt.vram_status, VramBudgetStatus::RedOverBudget);
    assert_eq!(receipt.effective_transition_ms, 0);
    assert_eq!(receipt.audio_spatial_profile, "BINAURAL_HRTF");
    assert_eq!(receipt.decklist_privacy_label, "CLOSED (HOST VALIDATION)");
    assert_eq!(receipt.digest_hex.len(), 16);
}

#[test]
fn reduced_motion_clamps_transitions_and_hud_snapshot_is_deterministic() {
    assert_eq!(effective_transition_ms(250, true, false), 0);
    assert_eq!(effective_transition_ms(250, false, true), 0);
    assert_eq!(effective_transition_ms(250, true, true), 0);
    assert_eq!(effective_transition_ms(250, false, false), 250);

    let bands = summarize_preset_vram_bands(ShellQualityTier::Low4GbMobile);
    assert_eq!(bands.len(), 7);
    assert_eq!(bands[0].status, VramBudgetStatus::Green);

    let s = LiveShellSettings::default();
    let snap_a = build_shell_vram_hud_snapshot(&s);
    let snap_b = build_shell_vram_hud_snapshot(&s);
    assert_eq!(snap_a, snap_b);
    assert_eq!(snap_a.tier_bands.len(), 7);
    assert!(snap_a.min_green_tier_label.is_some());
}
