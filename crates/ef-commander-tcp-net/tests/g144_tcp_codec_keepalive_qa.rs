#![forbid(unsafe_code)]

//! G144 QA suite verifying extended invisible/bidi display-char rejection,
//! streaming `EFNT` framing/nesting bounds, and keepalive/resume cursor safety
//! in `ef-commander-tcp-net`.

use ef_commander_tcp_net::{
    KeepaliveAction, KeepaliveConfig, KeepaliveScheduler, MAX_JSON_NESTING_DEPTH,
    MAX_PAYLOAD_BYTES, ResumeCursorGuard, ResumeSeqDecision, TcpNetError, WireMessage,
    capped_exponential_backoff_ms, encode_wire_frame, is_forbidden_display_char, try_pop_frame,
    validate_display_text, validate_json_nesting_depth,
};

#[test]
fn display_text_validator_rejects_extended_invisible_and_bidi_chars() {
    for ch in [
        '\u{00AD}', '\u{061C}', '\u{180E}', '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}',
        '\u{2060}', '\u{2065}', '\u{2066}', '\u{2069}', '\u{FEFF}', '\x07',
    ] {
        assert!(
            is_forbidden_display_char(ch),
            "expected U+{:04X} to be forbidden",
            ch as u32
        );
        let payload = format!("Alice{ch}Bob");
        assert!(validate_display_text(&payload, "player name", 64).is_err());
    }
    assert_eq!(
        validate_display_text("  Stelle_01  ", "player name", 64),
        Ok("Stelle_01")
    );
}

#[test]
fn streaming_frame_bounds_nesting_depth_and_keepalive_cursor_hold() {
    let deep = format!(
        "{}{}",
        "[".repeat(MAX_JSON_NESTING_DEPTH + 1),
        "]".repeat(MAX_JSON_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_json_nesting_depth(deep.as_bytes(), MAX_JSON_NESTING_DEPTH),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));

    let msg = WireMessage::Ping { nonce: 42 };
    let mut bytes = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).expect("valid frame");
    let frame = try_pop_frame(&mut bytes, MAX_PAYLOAD_BYTES)
        .expect("pop ok")
        .expect("frame present");
    assert_eq!(frame.message, msg);
    assert!(bytes.is_empty());

    assert!(
        KeepaliveScheduler::try_new(
            KeepaliveConfig {
                ping_interval_ms: 0,
                ..KeepaliveConfig::default()
            },
            0
        )
        .is_err()
    );

    let mut sched = KeepaliveScheduler::try_new(KeepaliveConfig::default(), 0).expect("valid");
    assert!(matches!(
        sched.poll(25_000),
        KeepaliveAction::SendPing { .. }
    ));
    assert_eq!(capped_exponential_backoff_ms(u32::MAX, 500, 30_000), 30_000);

    let mut cursor = ResumeCursorGuard::new();
    assert_eq!(cursor.accept_seq(0), ResumeSeqDecision::RejectZero);
    assert_eq!(cursor.accept_seq(1), ResumeSeqDecision::Accept);
    assert!(matches!(
        cursor.accept_seq(1),
        ResumeSeqDecision::RejectDuplicate { incoming: 1 }
    ));
    assert!(matches!(
        cursor.accept_seq(200),
        ResumeSeqDecision::RejectForwardJump { .. }
    ));
}
