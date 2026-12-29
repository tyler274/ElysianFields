//! Targeted regression tests for `ef_wasm_web_client` audit hardening.

#![forbid(unsafe_code)]

use ef_format_ruleset_engine::DecklistVisibility;
use ef_wasm_web_client::{
    BrowserPrivacyLockIndicator, ToastLevel, WasmArenaController, WasmCommand,
};

#[test]
fn onboarding_lesson_fails_closed_and_error_toasts_are_pure_ascii() {
    let mut ctrl = WasmArenaController::new();
    let snap = ctrl.handle_command(WasmCommand::CompleteOnboardingLesson {
        lesson_id: "nonexistent-\u{2014}-\x07".to_owned(),
    });
    assert!(
        snap.last_status.starts_with("error:"),
        "expected rejected status, got: {}",
        snap.last_status
    );
    assert!(snap.last_status.is_ascii());
    assert!(!snap.last_status.contains('\x07'));

    let toast = snap.toasts.last().expect("rejection toast emitted");
    assert_eq!(toast.level, ToastLevel::Error);
    assert!(toast.text.is_ascii());
    assert!(!toast.text.contains('\x07'));
}

#[test]
fn start_solo_resets_stale_zone_browser_and_auto_pass_state() {
    let mut ctrl = WasmArenaController::new();

    // Open zone browser with a search query before starting a new match.
    let opened = ctrl.handle_command(WasmCommand::OpenZoneBrowser {
        zone: "graveyard".to_owned(),
        seat_filter: Some(0),
        exile_sub_filter: None,
        search_query: Some("Sol Ring".to_owned()),
    });
    assert!(opened.zone_browser.is_open);

    let started = ctrl.handle_command(WasmCommand::StartSoloCommander {
        player_name: "Stelle".to_owned(),
        deck_id: "astral_express".to_owned(),
        bot_count: 3,
        seed: 77,
    });
    assert!(!started.zone_browser.is_open);
    assert!(started.zone_browser.search_query.is_empty());
    assert_eq!(started.priority_controls.last_auto_passed_count, 0);
    assert!(started.priority_controls.last_auto_pass_reason.is_none());
    assert!(started.last_status.is_ascii());
}

#[test]
fn snapshot_json_stays_valid_and_privacy_lock_and_chat_stay_fail_closed() {
    let mut ctrl = WasmArenaController::new();
    // Inject external error containing quotes, backslashes, newlines, and non-ASCII.
    ctrl.record_external_error("bad \"json\" \\ \n \u{2014}".to_owned());
    let raw = ctrl.snapshot_json();
    let parsed: serde_json::Value =
        serde_json::from_str(&raw).expect("snapshot_json must always be valid JSON");
    let status = parsed["last_status"].as_str().expect("last_status string");
    assert!(status.is_ascii());
    assert!(!status.contains('\n'));

    // Privacy lock defaults closed for opponents and open exposes full decklist.
    let closed = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false);
    assert!(closed.is_locked);
    assert!(!closed.opponents_can_view_commanders());
    assert!(!closed.opponents_can_view_main_deck());

    let open = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Open, false);
    assert!(!open.is_locked);
    assert!(open.opponents_can_view_main_deck());

    // Default table chat snapshot passes leak audit under strict hidden mode.
    let snap = ctrl.snapshot();
    assert!(snap.table_chat.leak_audit_passed);
    for cmd_label in &snap.profile.top_commanders {
        assert!(
            cmd_label.is_ascii(),
            "non-ASCII profile label: {cmd_label:?}"
        );
    }
    for link in &snap.profile.replay_links {
        assert!(link.is_ascii(), "non-ASCII replay link: {link:?}");
    }
    for vault in &snap.deck_vault.decks {
        assert!(
            vault.name.is_ascii(),
            "non-ASCII vault deck name: {:?}",
            vault.name
        );
    }
}
