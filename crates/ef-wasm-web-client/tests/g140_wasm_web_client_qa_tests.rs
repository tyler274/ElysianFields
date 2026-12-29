#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-wasm-web-client`.
//!
//! Covers WebSocket route and `/elysianfields` subpath URL validation, live
//! settings/VRAM boundary clamping, malformed JSON command resilience with
//! toast capping, command serialization round-trips, and deterministic snapshot
//! and HUD digest parity.

use ef_format_ruleset_engine::DecklistVisibility;
use ef_wasm_web_client::{
    BrowserAutoPassChip, BrowserListeningMode, BrowserLiveHudSnapshot, BrowserLiveSettingsAdapter,
    BrowserLiveSettingsUpdate, BrowserPrivacyLockIndicator, BrowserVramTier, MultiplayerStatus,
    ToastLevel, WasmArenaController, WasmCommand, WasmScreen, WasmSnapshot,
    apply_live_settings_pure, classify_browser_vram_tier,
};
use serde_json::json;

fn dispatch_json(ctrl: &mut WasmArenaController, raw: &str) -> WasmSnapshot {
    let out = ctrl.handle_command_json(raw);
    serde_json::from_str(&out).expect("controller must always return valid snapshot JSON")
}

#[test]
fn websocket_route_validation_and_elysianfields_subpath_handling() {
    let mut ctrl = WasmArenaController::new();

    // Reject empty, scheme-less, non-ws, and truncated URLs without changing state.
    for bad_url in [
        "",
        "   ",
        "ws://",
        "ws://a",
        "wss://",
        "http://example.invalid/elysianfields/ws",
        "https://example.invalid/elysianfields/ws",
        "javascript:alert(1)",
    ] {
        let payload = serde_json::to_string(&json!({
            "cmd": "ConnectWebSocket",
            "payload": { "url": bad_url }
        }))
        .expect("encode bad ws cmd");
        let snap = dispatch_json(&mut ctrl, &payload);
        assert!(
            snap.last_status.starts_with("error:"),
            "expected rejection for `{bad_url}`, got {}",
            snap.last_status
        );
        assert_eq!(snap.multiplayer.status, MultiplayerStatus::Disconnected);
        assert!(snap.multiplayer.url.is_none());
    }

    // Valid wss:// and ws:// URLs with /elysianfields subpath trim cleanly and route to Lobby.
    let sub_wss = "  wss://example.invalid/elysianfields/ws?room=alpha  ";
    let payload = serde_json::to_string(&json!({
        "cmd": "ConnectWebSocket",
        "payload": { "url": sub_wss }
    }))
    .expect("encode subpath cmd");
    let snap = dispatch_json(&mut ctrl, &payload);
    assert_eq!(snap.screen, WasmScreen::Lobby);
    assert_eq!(snap.multiplayer.status, MultiplayerStatus::Ready);
    assert_eq!(
        snap.multiplayer.url.as_deref(),
        Some("wss://example.invalid/elysianfields/ws?room=alpha")
    );
    assert!(
        snap.multiplayer
            .detail
            .contains("/elysianfields/ws?room=alpha")
    );

    let off = ctrl.handle_command(WasmCommand::DisconnectWebSocket);
    assert_eq!(off.multiplayer.status, MultiplayerStatus::Disconnected);
    assert!(off.multiplayer.url.is_none());

    // Exact screen slug routing parity across all five screens.
    for screen in [
        WasmScreen::MainMenu,
        WasmScreen::Deckbuilder,
        WasmScreen::Lobby,
        WasmScreen::Tabletop,
        WasmScreen::MatchSummary,
    ] {
        let s = ctrl.handle_command(WasmCommand::Navigate(screen));
        assert_eq!(s.screen, screen);
        assert_eq!(s.last_status, format!("navigated:{}", screen.slug()));
    }
}

#[test]
fn live_settings_clamping_vram_tiers_and_hud_digest_sensitivity() {
    // Transition ms clamps to 1000 when reduced_motion is false and forces 0 when true.
    let clamped = apply_live_settings_pure(
        u64::MAX,
        BrowserLiveSettingsUpdate {
            reduced_motion: false,
            requested_transition_ms: u16::MAX,
            listening_mode: BrowserListeningMode::SpeakersStereo,
            estimated_vram_mb: 750,
            vram_budget_mb: 1_000,
        },
    );
    assert_eq!(clamped.transition_skip_ms, 1_000);
    assert_eq!(clamped.restarts_required, 0);
    assert_eq!(clamped.hot_swap_count, u64::MAX);
    assert_eq!(clamped.vram_warning_tier, BrowserVramTier::Safe);

    let reduced = apply_live_settings_pure(
        5,
        BrowserLiveSettingsUpdate {
            reduced_motion: true,
            requested_transition_ms: 999,
            listening_mode: BrowserListeningMode::HeadphonesBinauralHrtf,
            estimated_vram_mb: 751,
            vram_budget_mb: 1_000,
        },
    );
    assert_eq!(reduced.transition_skip_ms, 0);
    assert_eq!(reduced.restarts_required, 0);
    assert_eq!(reduced.hot_swap_count, 6);
    assert_eq!(reduced.vram_warning_tier, BrowserVramTier::Amber);

    // Exact Amber/Critical boundaries and u32::MAX overflow safety.
    assert_eq!(
        classify_browser_vram_tier(900, 1_000),
        BrowserVramTier::Amber
    );
    assert_eq!(
        classify_browser_vram_tier(901, 1_000),
        BrowserVramTier::Critical
    );
    assert_eq!(
        classify_browser_vram_tier(u32::MAX, 1),
        BrowserVramTier::Critical
    );

    // Listening mode total mapper and ASCII badge labels.
    assert_eq!(
        BrowserListeningMode::from_u8_mod(0),
        BrowserListeningMode::HeadphonesBinauralHrtf
    );
    assert_eq!(
        BrowserListeningMode::from_u8_mod(1),
        BrowserListeningMode::SpeakersStereo
    );
    assert!(
        BrowserListeningMode::HeadphonesBinauralHrtf
            .badge_label()
            .is_ascii()
    );
    assert!(
        BrowserListeningMode::SpeakersStereo
            .badge_label()
            .is_ascii()
    );

    // HUD snapshot digest determinism and sensitivity to settings and privacy mode.
    let s_base = BrowserLiveSettingsAdapter::default();
    let p_closed = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Closed, false);
    let p_open = BrowserPrivacyLockIndicator::from_visibility(DecklistVisibility::Open, false);
    let chip = BrowserAutoPassChip::default();

    let h1 = BrowserLiveHudSnapshot::build(s_base.clone(), p_closed.clone(), chip.clone());
    let h2 = BrowserLiveHudSnapshot::build(s_base, p_closed, chip.clone());
    let h_open = BrowserLiveHudSnapshot::build(BrowserLiveSettingsAdapter::default(), p_open, chip);
    assert_eq!(h1, h2);
    assert_eq!(h1.digest_fnv1a, h2.digest_fnv1a);
    assert_ne!(h1.digest_fnv1a, h_open.digest_fnv1a);
}

#[test]
fn malformed_commands_never_panic_cap_toasts_and_keep_snapshots_deterministic() {
    let mut ctrl_a = WasmArenaController::new();
    let ctrl_b = WasmArenaController::new();

    // Fresh controllers emit byte-identical initial snapshot JSON.
    let init_a = ctrl_a.snapshot_json();
    let init_b = ctrl_b.snapshot_json();
    assert_eq!(init_a, init_b);
    let parsed_init: WasmSnapshot = serde_json::from_str(&init_a).expect("parse init snapshot");
    assert_eq!(parsed_init.revision, 1);

    // Exhaustive malformed command JSON cases must never panic and must yield valid snapshot JSON.
    let malformed = [
        "",
        "   ",
        "null",
        "[]",
        "{}",
        r#"{"cmd":"DoesNotExist"}"#,
        r#"{"cmd":"Navigate","payload":"InvalidScreen"}"#,
        r#"{"cmd":"GameAction","payload":{"action":"UnknownAction"}}"#,
        r#"{"cmd":"ApplyRule0Override","payload":"not-an-object"}"#,
        r#"{"cmd":"ImportDecklist","payload":{"raw_text":""}}"#,
        r#"{"cmd":"LoadSampleDecklist","payload":{"format":"bogus_fmt"}}"#,
        r#"{"cmd":"TogglePhaseStop","payload":"NotAStep"}"#,
        r#"{"cmd":"SendEmote","payload":{"emote":"unknown_emote"}}"#,
        r#"{"cmd":"AttackAllLegal"}"#,
        r#"{"cmd":"InspectCard","payload":{"card_id":123}}"#,
        r#"{"cmd":"ConnectWebSocket","payload":{"url":"ftp://bad"}}"#,
        r#"{"cmd":"ToggleFormat","payload":"not_a_format"}"#,
        r#"{"cmd":"ExportDecklist","payload":{"format":"moxfield_text"}}"#,
        r#"{"cmd":"StartSoloCommander","payload":{"player_name":123}}"#,
    ];

    let mut prev_rev = parsed_init.revision;
    for raw in malformed {
        let snap = dispatch_json(&mut ctrl_a, raw);
        assert!(
            snap.last_status.starts_with("error:"),
            "expected error status for `{raw}`, got `{}`",
            snap.last_status
        );
        assert!(
            snap.revision >= prev_rev,
            "revision must remain non-decreasing for `{raw}`"
        );
        prev_rev = snap.revision;
        assert!(
            snap.toasts.len() <= 8,
            "toast queue must remain capped at 8"
        );
    }

    // Out-of-range SetChatViewer seat falls back fail-closed to spectator view.
    let bad_viewer = dispatch_json(
        &mut ctrl_a,
        r#"{"cmd":"SetChatViewer","payload":{"seat":99}}"#,
    );
    assert_eq!(bad_viewer.last_status, "chat_viewer:spectator");

    // Large malformed payload string and external UTF-8 bridge error remain safe.
    let huge = format!(r#"{{"cmd":"Unknown","payload":"{}"}}"#, "X".repeat(32_768));
    let huge_snap = dispatch_json(&mut ctrl_a, &huge);
    assert!(huge_snap.last_status.starts_with("error:"));
    assert!(huge_snap.toasts.len() <= 8);

    ctrl_a.record_external_error("invalid utf-8 sequence".to_owned());
    let ext_snap = ctrl_a.snapshot();
    assert_eq!(
        ext_snap.toasts.last().expect("toast").level,
        ToastLevel::Error
    );
    assert!(
        ext_snap
            .toasts
            .last()
            .expect("toast")
            .text
            .contains("invalid utf-8 sequence")
    );
    assert!(ext_snap.toasts.len() <= 8);

    // Typed WasmCommand JSON round-trip sanity.
    let cmd = WasmCommand::ConnectWebSocket {
        url: "wss://example.invalid/elysianfields/ws".to_owned(),
    };
    let encoded = serde_json::to_string(&cmd).expect("encode cmd");
    let decoded: WasmCommand = serde_json::from_str(&encoded).expect("decode cmd");
    assert_eq!(decoded, cmd);
}
