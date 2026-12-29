#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-ws-multiplayer-gateway`.
//!
//! Covers RFC 6455 frame size caps and close-code error mapping, HTTP/WebSocket
//! upgrade validation, constant-time token and UUID auth checks, per-seat
//! decklist/zone redaction and voice fallback gating, AI proxy budget/spoiler
//! guards, and deterministic privacy digest parity.

use ef_ws_multiplayer_gateway::{
    AiBackendAvailability, AiBackendKind, AiProxyError, AiProxyRequest, DecklistVisibility,
    GATEWAY_FALLBACK_NARRATOR_UUID, GATEWAY_REPLAY_WINDOW_SIZE, GatewayDecklistFrame,
    GatewayDialogueVoiceMeta, GatewayVoiceProfile, MAX_AI_PROMPT_BYTES, MAX_CONTROL_PAYLOAD_BYTES,
    MAX_HTTP_HEADER_BYTES, MAX_WS_FRAME_BYTES, PROXY_SPOILER_BOOK_5A_INDEX, PROXY_SPOILER_MARKER,
    SeatAiBudgetState, SeatReplayWindow, SeatSeqDecision, WS_CLOSE_MESSAGE_TOO_BIG,
    WS_CLOSE_PROTOCOL_ERROR, WsFrameError, WsOpcode, compute_websocket_accept, ct_eq_bytes,
    encode_close_payload, encode_ws_frame, gateway_privacy_digest_hex, is_valid_uuid_syntax,
    parse_http_request, process_ai_proxy_exchange, redact_gateway_decklist_frame,
    sanitize_relayed_voice_meta, try_consume_ai_budget_pure, try_pop_ws_frame, validate_ws_upgrade,
};

const SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const SAMPLE_ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

fn parse_req(raw: &[u8]) -> ef_ws_multiplayer_gateway::HttpRequest {
    let mut buf = raw.to_vec();
    parse_http_request(&mut buf, MAX_HTTP_HEADER_BYTES)
        .expect("parse http")
        .expect("complete head")
        .0
}

#[test]
fn websocket_frame_size_caps_validation_and_error_close_codes() {
    // Reserved bits (RSV1..RSV3) fail closed with 1002.
    let mut rsv_buf = vec![0x91, 0x80, 0x00, 0x00, 0x00, 0x00];
    let rsv_err =
        try_pop_ws_frame(&mut rsv_buf, true, MAX_WS_FRAME_BYTES).expect_err("rsv must fail");
    assert!(matches!(rsv_err, WsFrameError::ReservedBitsSet { rsv: 1 }));
    assert_eq!(rsv_err.close_code(), WS_CLOSE_PROTOCOL_ERROR);

    // Reserved opcodes fail closed with 1002.
    for bad_op in [0x3_u8, 0x4, 0x7, 0xB, 0xF] {
        let mut op_buf = vec![0x80 | bad_op, 0x80, 0, 0, 0, 0];
        let err =
            try_pop_ws_frame(&mut op_buf, true, MAX_WS_FRAME_BYTES).expect_err("bad opcode fails");
        assert!(matches!(err, WsFrameError::InvalidOpcode { opcode } if opcode == bad_op));
        assert_eq!(err.close_code(), WS_CLOSE_PROTOCOL_ERROR);
    }

    // Fragmented control frame and oversized control frame fail closed with 1002.
    let mut frag_ping = vec![0x09, 0x80, 0, 0, 0, 0];
    let frag_err =
        try_pop_ws_frame(&mut frag_ping, true, MAX_WS_FRAME_BYTES).expect_err("frag ping fails");
    assert_eq!(frag_err, WsFrameError::FragmentedControlFrame);
    assert_eq!(frag_err.close_code(), WS_CLOSE_PROTOCOL_ERROR);

    let mut big_ctrl = vec![0x89, 0x80 | 126, 0, 126, 0, 0, 0, 0];
    let ctrl_err =
        try_pop_ws_frame(&mut big_ctrl, true, MAX_WS_FRAME_BYTES).expect_err("big ctrl fails");
    assert_eq!(
        ctrl_err,
        WsFrameError::ControlPayloadTooLarge { actual: 126 }
    );
    assert_eq!(ctrl_err.close_code(), WS_CLOSE_PROTOCOL_ERROR);

    // Masking mismatch fails closed with 1002.
    let mut unmasked = encode_ws_frame(WsOpcode::Text, b"hi", None);
    let mask_err =
        try_pop_ws_frame(&mut unmasked, true, MAX_WS_FRAME_BYTES).expect_err("unmasked fails");
    assert_eq!(
        mask_err,
        WsFrameError::MaskingViolation {
            expected: true,
            actual: false
        }
    );
    assert_eq!(mask_err.close_code(), WS_CLOSE_PROTOCOL_ERROR);

    // Non-minimal 16-bit and 64-bit length encodings and high-bit-set 64-bit length fail closed.
    let mut non_min_16 = vec![0x82, 0x80 | 126, 0, 125, 0, 0, 0, 0];
    assert_eq!(
        try_pop_ws_frame(&mut non_min_16, true, MAX_WS_FRAME_BYTES).expect_err("non-min 16"),
        WsFrameError::InvalidLengthEncoding
    );
    let mut non_min_64 = vec![0x82, 0x80 | 127];
    non_min_64.extend_from_slice(&u64::from(u16::MAX).to_be_bytes());
    non_min_64.extend_from_slice(&[0; 4]);
    assert_eq!(
        try_pop_ws_frame(&mut non_min_64, true, MAX_WS_FRAME_BYTES).expect_err("non-min 64"),
        WsFrameError::InvalidLengthEncoding
    );
    let mut high_bit_64 = vec![0x82, 0x80 | 127];
    high_bit_64.extend_from_slice(&(1_u64 << 63).to_be_bytes());
    high_bit_64.extend_from_slice(&[0; 4]);
    assert_eq!(
        try_pop_ws_frame(&mut high_bit_64, true, MAX_WS_FRAME_BYTES).expect_err("high bit 64"),
        WsFrameError::InvalidLengthEncoding
    );

    // Caller cap above MAX_WS_FRAME_BYTES still clamps to 1 MiB and maps to close code 1009.
    let declared = (MAX_WS_FRAME_BYTES + 1) as u64;
    let mut over_cap = vec![0x82, 0x80 | 127];
    over_cap.extend_from_slice(&declared.to_be_bytes());
    over_cap.extend_from_slice(&[0; 4]);
    let cap_err = try_pop_ws_frame(&mut over_cap, true, usize::MAX).expect_err("1 MiB + 1 fails");
    assert_eq!(
        cap_err,
        WsFrameError::PayloadTooLarge {
            actual: declared,
            max: MAX_WS_FRAME_BYTES,
        }
    );
    assert_eq!(cap_err.close_code(), WS_CLOSE_MESSAGE_TOO_BIG);
    assert_eq!(
        WsFrameError::InvalidUtf8.close_code(),
        WS_CLOSE_PROTOCOL_ERROR
    );

    // 64-bit extended payload round-trips cleanly within MAX_WS_FRAME_BYTES.
    let big_payload = vec![0x5A_u8; 65_536];
    let key = [0x12, 0x34, 0x56, 0x78];
    let mut wire = encode_ws_frame(WsOpcode::Binary, &big_payload, Some(key));
    let decoded = try_pop_ws_frame(&mut wire, true, MAX_WS_FRAME_BYTES)
        .expect("decode 64 KiB frame")
        .expect("complete frame");
    assert!(wire.is_empty());
    assert!(decoded.fin);
    assert_eq!(decoded.opcode, WsOpcode::Binary);
    assert_eq!(decoded.payload, big_payload);

    // Close frame payload truncates on a UTF-8 char boundary within 125 bytes.
    let utf8_reason = "\u{00E9}".repeat(80);
    let close_payload = encode_close_payload(WS_CLOSE_PROTOCOL_ERROR, &utf8_reason);
    assert!(close_payload.len() <= MAX_CONTROL_PAYLOAD_BYTES);
    assert!(std::str::from_utf8(&close_payload[2..]).is_ok());
}

#[test]
fn upgrade_http_header_and_auth_primitive_validation() {
    // Multi-token Connection header succeeds and matches RFC accept digest.
    let valid_raw = format!(
        "GET /ws?room=alpha HTTP/1.1\r\n\
         Host: example.invalid\r\n\
         Upgrade: WebSocket\r\n\
         Connection: keep-alive, Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: {SAMPLE_KEY}\r\n\
         \r\n"
    );
    let req = parse_req(valid_raw.as_bytes());
    let accept = validate_ws_upgrade(&req).expect("valid multi-token upgrade");
    assert_eq!(accept, SAMPLE_ACCEPT);
    assert_eq!(accept, compute_websocket_accept(SAMPLE_KEY));

    // Reject method, path, upgrade, connection, version, and invalid key variants.
    let cases = [
        format!(
            "POST /ws HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\n\r\n"
        ),
        format!(
            "GET /other HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\n\r\n"
        ),
        format!(
            "GET /ws HTTP/1.1\r\nUpgrade: h2c\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\n\r\n"
        ),
        format!(
            "GET /ws HTTP/1.1\r\nUpgrade: websocket\r\nConnection: keep-alive\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\n\r\n"
        ),
        format!(
            "GET /ws HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 12\r\nSec-WebSocket-Key: {SAMPLE_KEY}\r\n\r\n"
        ),
        "GET /ws HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key:    \r\n\r\n"
            .to_owned(),
        format!(
            "GET /ws HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {}\r\n\r\n",
            "k".repeat(129)
        ),
    ];
    for raw in cases {
        let parsed = parse_req(raw.as_bytes());
        assert!(validate_ws_upgrade(&parsed).is_err(), "must reject: {raw}");
    }

    // HTTP parser rejects oversized headers, invalid UTF-8, bad version, malformed line, empty name.
    let mut over = vec![b'A'; MAX_HTTP_HEADER_BYTES + 1];
    assert!(parse_http_request(&mut over, MAX_HTTP_HEADER_BYTES).is_err());

    let mut bad_utf8 = b"GET / HTTP/1.1\r\nX-Bad: \xFF\xFE\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut bad_utf8, MAX_HTTP_HEADER_BYTES).is_err());

    let mut bad_ver = b"GET / HTTP/2.0\r\nHost: x\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut bad_ver, MAX_HTTP_HEADER_BYTES).is_err());

    let mut no_colon = b"GET / HTTP/1.1\r\nInvalidHeader\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut no_colon, MAX_HTTP_HEADER_BYTES).is_err());

    let mut empty_name = b"GET / HTTP/1.1\r\n: value\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut empty_name, MAX_HTTP_HEADER_BYTES).is_err());

    // Duplicate headers join with comma-space.
    let dup = parse_req(b"GET / HTTP/1.1\r\nConnection: keep-alive\r\nConnection: Upgrade\r\n\r\n");
    assert_eq!(dup.header("connection"), Some("keep-alive, Upgrade"));
    assert!(dup.header_contains_token_ignore_ascii_case("connection", "upgrade"));

    // Constant-time token comparison and UUID syntax boundaries.
    assert!(ct_eq_bytes(&[], &[]));
    assert!(!ct_eq_bytes(&[], &[0]));
    assert!(!ct_eq_bytes(b"token-a", b"token-b"));
    assert!(is_valid_uuid_syntax(GATEWAY_FALLBACK_NARRATOR_UUID));
    assert!(is_valid_uuid_syntax("00613A3B-6460-4B4C-81DF-13B06418310E"));
    assert!(!is_valid_uuid_syntax("00613a3b-6460-4b4c-81df-13b06418310"));
    assert!(!is_valid_uuid_syntax(
        "00613a3b_6460-4b4c-81df-13b06418310e"
    ));
    assert!(!is_valid_uuid_syntax(
        "00613a3b-6460-4b4c-81df-13b06418310g"
    ));
}

#[test]
fn per_seat_redaction_replay_window_voice_fallback_and_ai_guards() {
    let frame = GatewayDecklistFrame {
        owner_seat: 2,
        deck_card_count: 100,
        commanders: vec!["Stelle, Trailblazer".to_owned()],
        decklist_cards: vec!["Sol Ring".to_owned(), "Command Tower".to_owned()],
        hand_cards: vec!["Counterspell".to_owned()],
        library_order: vec!["Top Card".to_owned()],
    };

    // Unauthenticated spectator (recipient_seat: None) never sees hands or library even when Open.
    let spec_open =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Open, None, false, false);
    assert!(!spec_open.decklist_redacted);
    assert!(spec_open.hidden_zones_redacted);
    assert!(spec_open.hand_cards.is_empty());
    assert!(spec_open.library_order.is_empty());

    let spec_closed =
        redact_gateway_decklist_frame(&frame, DecklistVisibility::Closed, None, false, false);
    assert!(spec_closed.decklist_redacted);
    assert!(spec_closed.hidden_zones_redacted);
    assert!(spec_closed.commanders.is_empty());
    assert!(spec_closed.decklist_cards.is_empty());

    // Commercial mode enforces fallback UUID for non_commercial_only voice and normalizes fallback.
    let valid_clone_uuid = "11111111-2222-3333-4444-555555555555";
    let nc_meta = GatewayDialogueVoiceMeta {
        speaker_id: "stelle".to_owned(),
        voice_uuid: valid_clone_uuid.to_owned(),
        non_commercial_only: true,
        fallback_voice_uuid: "bad-fallback".to_owned(),
        used_fallback: false,
    };
    let nc_out = sanitize_relayed_voice_meta(&nc_meta, GatewayVoiceProfile::NonCommercial);
    assert!(!nc_out.used_fallback);
    assert_eq!(nc_out.voice_uuid, valid_clone_uuid);
    assert_eq!(nc_out.fallback_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);

    let comm_out = sanitize_relayed_voice_meta(&nc_meta, GatewayVoiceProfile::Commercial);
    assert!(comm_out.used_fallback);
    assert!(!comm_out.non_commercial_only);
    assert_eq!(comm_out.voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);
    assert_eq!(comm_out.fallback_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);

    // Commercial-safe voice keeps its UUID while fallback is locked to narrator UUID.
    let ok_comm_meta = GatewayDialogueVoiceMeta {
        speaker_id: "narrator".to_owned(),
        voice_uuid: valid_clone_uuid.to_owned(),
        non_commercial_only: false,
        fallback_voice_uuid: "99999999-8888-7777-6666-555555555555".to_owned(),
        used_fallback: false,
    };
    let ok_comm_out = sanitize_relayed_voice_meta(&ok_comm_meta, GatewayVoiceProfile::Commercial);
    assert!(!ok_comm_out.used_fallback);
    assert_eq!(ok_comm_out.voice_uuid, valid_clone_uuid);
    assert_eq!(
        ok_comm_out.fallback_voice_uuid,
        GATEWAY_FALLBACK_NARRATOR_UUID
    );

    // Replay window clamps zero max_forward_jump to 1 and guards stale windows.
    let mut strict_win = SeatReplayWindow::new(0);
    assert_eq!(strict_win.max_forward_jump, 1);
    assert_eq!(strict_win.check_and_advance(5), SeatSeqDecision::Accepted);
    assert_eq!(
        strict_win.check_and_advance(7),
        SeatSeqDecision::RejectedFutureJump
    );
    assert_eq!(strict_win.check_and_advance(6), SeatSeqDecision::Accepted);
    assert_eq!(
        strict_win.check_and_advance(6),
        SeatSeqDecision::RejectedDuplicateReplay
    );

    // Deterministic privacy digest parity and sensitivity to seq and voice state.
    let d1 = gateway_privacy_digest_hex(&spec_closed, &comm_out, 6);
    let d2 = gateway_privacy_digest_hex(&spec_closed, &comm_out, 6);
    let d_seq = gateway_privacy_digest_hex(&spec_closed, &comm_out, 7);
    let d_voice = gateway_privacy_digest_hex(&spec_closed, &nc_out, 6);
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);
    assert_ne!(d1, d_seq);
    assert_ne!(d1, d_voice);

    // AI proxy: empty prompt rejected, exact cap accepted, u32 overflow rejected, spoiler scrubbed.
    let avail = AiBackendAvailability {
        gemini_configured: true,
        local_gpu_configured: false,
        commercial_mode: true,
    };
    let empty_req = AiProxyRequest {
        seat_index: 0,
        requested_backend: AiBackendKind::GeminiApiFreeTier,
        spoiler_book_index: PROXY_SPOILER_BOOK_5A_INDEX - 1,
        prompt_text: String::new(),
        estimated_tokens: 1,
        voice_uuid: valid_clone_uuid.to_owned(),
        voice_non_commercial_only: true,
    };
    assert_eq!(
        process_ai_proxy_exchange(&empty_req, "ok", avail, SeatAiBudgetState::default()),
        Err(AiProxyError::InvalidPromptSize {
            bytes: 0,
            max: MAX_AI_PROMPT_BYTES,
        })
    );
    assert!(
        try_consume_ai_budget_pure(
            SeatAiBudgetState {
                requests_used: 0,
                tokens_used: u32::MAX,
                max_requests: 16,
                max_tokens: u32::MAX,
            },
            1
        )
        .is_none()
    );

    let bidi = concat!("\u{202E}", "x", "u", "l", "i", "h", "i", "n");
    let exact_req = AiProxyRequest {
        prompt_text: "A".repeat(MAX_AI_PROMPT_BYTES),
        ..empty_req
    };
    let decision = process_ai_proxy_exchange(&exact_req, bidi, avail, SeatAiBudgetState::default())
        .expect("exact prompt size succeeds");
    assert!(decision.reply_spoiler_scrubbed);
    assert_eq!(decision.sanitized_reply, PROXY_SPOILER_MARKER);
    assert!(decision.voice_fallback_used);
    assert_eq!(decision.active_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);
    const {
        assert!(GATEWAY_REPLAY_WINDOW_SIZE == 64);
    }
}
