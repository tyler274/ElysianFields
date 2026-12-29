//! Targeted regression tests for `ef_ws_multiplayer_gateway` audit hardening.

#![forbid(unsafe_code)]

use ef_ws_multiplayer_gateway::http::{
    MAX_HTTP_HEADER_BYTES, parse_http_request, validate_download_base_url,
};
use ef_ws_multiplayer_gateway::privacy_and_replay_guard::{
    DecklistVisibility, GatewayDecklistFrame, GatewayDialogueVoiceMeta, GatewayVoiceProfile,
    SeatReplayWindow, SeatSeqDecision, redact_gateway_decklist_frame, sanitize_relayed_voice_meta,
};
use ef_ws_multiplayer_gateway::ws::{WsOriginPolicy, validate_ws_upgrade_with_policy};

#[test]
fn http_parser_rejects_bare_lf_header_smuggling_and_bad_versions() {
    let mut bare_lf =
        b"GET /ws HTTP/1.1\r\nHost: localhost\r\nOrigin: https://good.example\nX-Evil: 1\r\n\r\n"
            .to_vec();
    let err = parse_http_request(&mut bare_lf, MAX_HTTP_HEADER_BYTES)
        .expect_err("bare LF inside header must be rejected");
    assert_eq!(err, "crlf in http header");

    let mut bad_ver = b"GET /healthz HTTP/1.9\r\nHost: localhost\r\n\r\n".to_vec();
    let err = parse_http_request(&mut bad_ver, MAX_HTTP_HEADER_BYTES)
        .expect_err("non-1.0/1.1 HTTP version must be rejected");
    assert_eq!(err, "unsupported http version");

    let mut ok_req = b"GET /ws HTTP/1.1\r\nHost: localhost:8080\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nOrigin: https://evil.example\r\nOrigin: https://good.example\r\n\r\n".to_vec();
    let (req, _) = parse_http_request(&mut ok_req, MAX_HTTP_HEADER_BYTES)
        .expect("parse succeeds")
        .expect("complete request");
    let policy = WsOriginPolicy::from_origins(["https://good.example"]);
    assert!(validate_ws_upgrade_with_policy(&req, &policy).is_err());
}

#[test]
fn download_base_url_rejects_control_spaces_and_non_ascii() {
    assert!(validate_download_base_url("https://cdn.example.com/files").is_ok());
    assert!(validate_download_base_url("/downloads/files").is_ok());
    assert!(validate_download_base_url("https://cdn.example.com/files\x07").is_err());
    assert!(validate_download_base_url("https://cdn.example.com/my files").is_err());
    assert!(validate_download_base_url("https://cdn.example.com/\u{2014}").is_err());
    assert!(validate_download_base_url("javascript:alert(1)").is_err());
}

#[test]
fn replay_window_redaction_and_commercial_voice_gate_fail_closed() {
    let mut win = SeatReplayWindow::default();
    assert_eq!(win.check_and_advance(0), SeatSeqDecision::RejectedZero);
    assert_eq!(win.check_and_advance(5), SeatSeqDecision::Accepted);
    assert_eq!(
        win.check_and_advance(5),
        SeatSeqDecision::RejectedDuplicateReplay
    );
    assert_eq!(
        win.check_and_advance(100),
        SeatSeqDecision::RejectedFutureJump
    );

    let frame = GatewayDecklistFrame {
        owner_seat: 0,
        deck_card_count: 100,
        commanders: vec!["Stelle".to_owned()],
        decklist_cards: vec!["Sol Ring".to_owned()],
        hand_cards: vec!["SecretHand".to_owned()],
        library_order: vec!["SecretTop".to_owned()],
    };
    let redacted =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, Some(1), false, false);
    assert!(redacted.decklist_redacted);
    assert!(redacted.hidden_zones_redacted);
    assert!(redacted.decklist_cards.is_empty());
    assert!(redacted.hand_cards.is_empty());
    assert!(redacted.library_order.is_empty());

    let voice = sanitize_relayed_voice_meta(
        &GatewayDialogueVoiceMeta {
            speaker_id: "march_7th".to_owned(),
            voice_uuid: "12345678-1234-1234-1234-1234567890ab".to_owned(),
            non_commercial_only: true,
            fallback_voice_uuid: "not-a-uuid".to_owned(),
            used_fallback: false,
        },
        GatewayVoiceProfile::Commercial,
    );
    assert!(voice.used_fallback);
    assert!(!voice.non_commercial_only);
    assert_eq!(voice.speaker_id, "aha_narrator");
}
