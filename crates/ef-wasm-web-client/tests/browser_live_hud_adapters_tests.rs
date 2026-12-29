//! Integration tests for browser WASM live settings, HRTF toggle, VRAM warning tiers,
//! Rule-0 `DecklistVisibility` lock indicator, and smart auto-pass interrupt chip.

use ef_format_ruleset_engine::DecklistVisibility;
use ef_wasm_web_client::{
    BrowserAutoPassChip, BrowserAutoPassState, BrowserListeningMode, BrowserLiveHudSnapshot,
    BrowserLiveSettingsAdapter, BrowserLiveSettingsUpdate, BrowserPrivacyLockIndicator,
    BrowserVramTier, classify_browser_vram_tier,
};

#[test]
fn live_settings_hot_swap_zero_restarts_and_reduced_motion_zero_ms() {
    let mut adapter = BrowserLiveSettingsAdapter::default();
    assert_eq!(adapter.restarts_required, 0);
    assert_eq!(
        adapter.listening_mode,
        BrowserListeningMode::HeadphonesBinauralHrtf
    );

    adapter.apply_update(&BrowserLiveSettingsUpdate {
        reduced_motion: true,
        requested_transition_ms: 450,
        listening_mode: BrowserListeningMode::SpeakersStereo,
        estimated_vram_mb: 1_550,
        vram_budget_mb: 1_848,
    });
    assert!(adapter.reduced_motion);
    assert_eq!(adapter.transition_skip_ms, 0);
    assert_eq!(adapter.listening_mode, BrowserListeningMode::SpeakersStereo);
    assert_eq!(adapter.vram_warning_tier, BrowserVramTier::Amber);
    assert_eq!(adapter.restarts_required, 0);
    assert_eq!(adapter.hot_swap_count, 1);

    adapter.toggle_listening_mode();
    assert_eq!(
        adapter.listening_mode,
        BrowserListeningMode::HeadphonesBinauralHrtf
    );
    assert_eq!(adapter.restarts_required, 0);
    assert_eq!(adapter.hot_swap_count, 2);

    assert_eq!(
        classify_browser_vram_tier(500, 1_848),
        BrowserVramTier::Safe
    );
    assert_eq!(
        classify_browser_vram_tier(1_800, 1_848),
        BrowserVramTier::Critical
    );
    assert_eq!(classify_browser_vram_tier(10, 0), BrowserVramTier::Critical);
    assert_eq!(classify_browser_vram_tier(0, 0), BrowserVramTier::Safe);
}

#[test]
fn privacy_lock_indicator_respects_decklist_visibility_ssot() {
    let closed = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false);
    assert!(closed.is_locked);
    assert!(closed.host_can_validate);
    assert!(!closed.opponents_can_view_commanders());
    assert!(!closed.opponents_can_view_main_deck());

    let cmd_only = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, true);
    assert!(cmd_only.is_locked);
    assert!(cmd_only.opponents_can_view_commanders());
    assert!(!cmd_only.opponents_can_view_main_deck());

    let open = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Open, false);
    assert!(!open.is_locked);
    assert!(open.opponents_can_view_commanders());
    assert!(open.opponents_can_view_main_deck());
}

#[test]
fn auto_pass_chip_interrupts_resumes_and_produces_deterministic_digest() {
    let mut chip = BrowserAutoPassChip::default();
    assert_eq!(chip.state, BrowserAutoPassState::SmartAutoPassActive);

    // No legal response keeps auto-pass active.
    chip.on_stack_item("Opt", false);
    assert_eq!(chip.state, BrowserAutoPassState::SmartAutoPassActive);

    // Legal response interrupts auto-pass cleanly.
    chip.on_stack_item("Counterspell", true);
    assert_eq!(chip.state, BrowserAutoPassState::StackInterrupted);
    assert!(chip.can_resume);
    assert!(chip.chip_label.contains("Counterspell"));

    let snap_1 = BrowserLiveHudSnapshot::build(
        BrowserLiveSettingsAdapter::default(),
        BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false),
        chip.clone(),
    );
    let snap_2 = BrowserLiveHudSnapshot::build(
        BrowserLiveSettingsAdapter::default(),
        BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false),
        chip.clone(),
    );
    assert_eq!(snap_1.digest_fnv1a, snap_2.digest_fnv1a);
    assert_ne!(snap_1.digest_fnv1a, 0);

    chip.begin_new_turn();
    assert_eq!(chip.state, BrowserAutoPassState::SmartAutoPassActive);

    chip.hold_full_control();
    assert_eq!(chip.state, BrowserAutoPassState::HoldFullControl);
    chip.resume_smart_auto_pass();
    assert_eq!(chip.state, BrowserAutoPassState::SmartAutoPassActive);
}
