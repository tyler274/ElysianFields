//! G146.61 E2E tests for `ef-playable-shell`.
//!
//! Covers control/invisible/bidi rejection in `SaveProfileV1::player_id`,
//! 7-tier VRAM budget zero-restart hot-swap invariants, and reduced-motion
//! 0 ms transition clamping.

#![forbid(unsafe_code)]

use ef_playable_shell::{
    A11yInputMode, CANONICAL_VRAM_TIER_SPECS, LiveShellSettings, SaveProfileV1, ShellError,
    ShellQualityTier, VramBudgetStatus, apply_live_settings_hotswap, classify_vram_budget,
    effective_transition_ms,
};

#[test]
fn save_profile_rejects_invisible_bidi_and_shell_hotswap_stays_safe() {
    for bad_id in [
        "",
        "   ",
        "\u{200B}\u{202E}",
        "pilot\u{202E}",
        "pilot\u{200B}",
        "pilot\u{FEFF}",
        "pilot\x00",
        "pilot\x1b",
    ] {
        assert!(
            matches!(
                SaveProfileV1::new_default(bad_id),
                Err(ShellError::InvalidSaveField {
                    field: "player_id",
                    ..
                })
            ),
            "expected InvalidSaveField for {bad_id:?}"
        );
    }

    let ok = SaveProfileV1::new_default("stelle").expect("valid profile");
    assert_eq!(ok.player_id, "stelle");

    assert_eq!(CANONICAL_VRAM_TIER_SPECS.len(), 7);
    assert_eq!(classify_vram_budget(10, 0), VramBudgetStatus::RedOverBudget);
    assert_eq!(effective_transition_ms(200, true, false), 0);
    assert_eq!(effective_transition_ms(200, false, true), 0);

    let settings = LiveShellSettings {
        quality_tier: ShellQualityTier::Low4GbMobile,
        vram_budget_mib: 4_096,
        reduced_motion: true,
        skip_transitions_0ms: false,
        headphone_binaural_hrtf: true,
        decklists_visible: false,
        input_mode: A11yInputMode::Keyboard,
    };
    let (_, receipt) = apply_live_settings_hotswap(settings);
    assert_eq!(receipt.restarts_required, 0);
    assert_eq!(receipt.effective_transition_ms, 0);
    assert_eq!(receipt.decklist_privacy_label, "CLOSED (HOST VALIDATION)");
}
