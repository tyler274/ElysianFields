//! Integration tests for zero-restart live settings hot-swap, VRAM warnings,
//! accessibility routing, HRTF toggle, and DecklistVisibility lock indicator.

use ef_playable_shell::{
    A11yInputMode, LiveShellSettings, ShellQualityTier, VramBudgetStatus,
    apply_live_settings_hotswap,
};

#[test]
fn live_hotswap_requires_zero_restarts_and_classifies_vram_pressure() {
    let green_req = LiveShellSettings {
        quality_tier: ShellQualityTier::Balanced60,
        vram_budget_mib: 4_096,
        ..LiveShellSettings::default()
    };
    let (_, r_green) = apply_live_settings_hotswap(green_req);
    assert_eq!(r_green.restarts_required, 0);
    assert_eq!(r_green.vram_status, VramBudgetStatus::Green);
    assert_eq!(r_green.effective_transition_ms, 250);
    assert_eq!(r_green.audio_spatial_profile, "BINAURAL_HRTF");
    assert_eq!(r_green.decklist_privacy_label, "CLOSED (HOST VALIDATION)");
    assert_eq!(r_green.digest_hex.len(), 16);

    let amber_req = LiveShellSettings {
        quality_tier: ShellQualityTier::HighDesktop,
        vram_budget_mib: 3_600,
        ..green_req
    };
    let (_, r_amber) = apply_live_settings_hotswap(amber_req);
    assert_eq!(r_amber.restarts_required, 0);
    assert_eq!(r_amber.vram_status, VramBudgetStatus::Amber);

    let red_req = LiveShellSettings {
        quality_tier: ShellQualityTier::CinematicFullRt,
        vram_budget_mib: 4_096,
        ..green_req
    };
    let (_, r_red) = apply_live_settings_hotswap(red_req);
    assert_eq!(r_red.restarts_required, 0);
    assert_eq!(r_red.vram_status, VramBudgetStatus::RedOverBudget);
}

#[test]
fn accessibility_routing_reduced_motion_hrtf_and_privacy_labels_update_live() {
    let cfg = LiveShellSettings {
        quality_tier: ShellQualityTier::Low4GbMobile,
        vram_budget_mib: 2_048,
        reduced_motion: true,
        skip_transitions_0ms: false,
        headphone_binaural_hrtf: false,
        decklists_visible: true,
        input_mode: A11yInputMode::Gamepad,
    };
    let (_, r1) = apply_live_settings_hotswap(cfg);
    let (_, r2) = apply_live_settings_hotswap(cfg);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.restarts_required, 0);
    assert_eq!(r1.effective_transition_ms, 0);
    assert_eq!(r1.audio_spatial_profile, "STEREO_SPEAKERS");
    assert_eq!(r1.decklist_privacy_label, "OPEN (RULE-0)");
    assert_eq!(r1.input_mode_label, "GAMEPAD");
}
