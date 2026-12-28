#![forbid(unsafe_code)]

//! G144 QA verifying playable-shell zero-restart hot-swap receipts, canonical
//! 7-tier VRAM parity (`2..=24 GiB`), accessibility `0 ms` clamping, and pure-ASCII labels.

use ef_playable_shell::{
    A11yInputMode, CANONICAL_VRAM_TIER_SPECS, LiveShellSettings, ShellQualityTier,
    VramBudgetStatus, apply_hotswap_zero_restart, apply_live_settings_hotswap,
    build_shell_vram_hud_snapshot, classify_vram_budget, effective_transition_ms,
};

#[test]
fn shell_hotswap_receipts_keep_zero_restarts_ascii_labels_and_7tier_parity() {
    let expected_totals: [u32; 7] = [2_048, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    let expected_usable: [u32; 7] = [1_844, 3_687, 5_530, 7_373, 11_060, 14_746, 22_119];
    assert_eq!(CANONICAL_VRAM_TIER_SPECS.len(), 7);
    for (idx, spec) in CANONICAL_VRAM_TIER_SPECS.iter().enumerate() {
        assert_eq!(spec.1, expected_totals[idx]);
        assert_eq!(spec.2, expected_usable[idx]);
        assert!(spec.0.is_ascii());
    }

    let settings = LiveShellSettings {
        quality_tier: ShellQualityTier::HighDesktop,
        vram_budget_mib: 6_144,
        reduced_motion: true,
        skip_transitions_0ms: false,
        headphone_binaural_hrtf: true,
        decklists_visible: false,
        input_mode: A11yInputMode::Gamepad,
    };
    let (applied_const, restarts) = apply_hotswap_zero_restart(settings);
    assert_eq!(restarts, 0);
    assert_eq!(applied_const, settings);

    let (applied_a, receipt_a) = apply_live_settings_hotswap(settings);
    let (_, receipt_b) = apply_live_settings_hotswap(settings);
    assert_eq!(applied_a, settings);
    assert_eq!(receipt_a, receipt_b);
    assert_eq!(receipt_a.restarts_required, 0);
    assert_eq!(receipt_a.effective_transition_ms, 0);
    assert_eq!(receipt_a.audio_spatial_profile, "BINAURAL_HRTF");
    assert_eq!(receipt_a.decklist_privacy_label, "CLOSED (HOST VALIDATION)");
    assert_eq!(receipt_a.input_mode_label, "GAMEPAD");
    assert!(receipt_a.digest_hex.is_ascii());

    let snap = build_shell_vram_hud_snapshot(&settings);
    assert_eq!(snap.configured_status, VramBudgetStatus::Green);
    assert_eq!(snap.tier_bands.len(), 7);
}

#[test]
fn transition_clamping_and_vram_classification_boundaries_hold() {
    assert_eq!(effective_transition_ms(250, false, false), 250);
    assert_eq!(effective_transition_ms(250, true, false), 0);
    assert_eq!(effective_transition_ms(250, false, true), 0);

    assert_eq!(classify_vram_budget(0, 0), VramBudgetStatus::RedOverBudget);
    assert_eq!(classify_vram_budget(800, 1_000), VramBudgetStatus::Green);
    assert_eq!(classify_vram_budget(801, 1_000), VramBudgetStatus::Amber);
    assert_eq!(
        classify_vram_budget(1_001, 1_000),
        VramBudgetStatus::RedOverBudget
    );
}
