#![forbid(unsafe_code)]
//! G146.34 end-to-end QA suite for `ef-commander-tcp-net`:
//! - Rejects control, C1, invisible, and bidi characters in display text
//! - Enforces JSON nesting cap, streaming `EFNT` framing bounds, and replay cursor guards

use ef_commander_tcp_net::{
    MAX_JSON_NESTING_DEPTH, MAX_PAYLOAD_BYTES, ResumeCursorGuard, ResumeSeqDecision, TcpNetError,
    WireMessage, encode_wire_frame, try_pop_frame, validate_display_text,
    validate_json_nesting_depth,
};

#[test]
fn tcp_net_display_text_framing_nesting_and_replay_cursor_fail_closed() {
    for bad in [
        "a\0b",
        "a\x07b",
        "a\u{0085}b",
        "a\u{200B}b",
        "a\u{202E}b",
        "a\u{FEFF}b",
    ] {
        assert!(validate_display_text(bad, "name", 64).is_err());
    }
    assert_eq!(
        validate_display_text("  Pilot_1  ", "name", 64),
        Ok("Pilot_1")
    );

    let deep = format!(
        "{}{}",
        "[".repeat(MAX_JSON_NESTING_DEPTH + 1),
        "]".repeat(MAX_JSON_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_json_nesting_depth(deep.as_bytes(), MAX_JSON_NESTING_DEPTH),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));

    let msg = WireMessage::Ping { nonce: 7 };
    let mut wire = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).expect("encode");
    let popped = try_pop_frame(&mut wire, MAX_PAYLOAD_BYTES)
        .expect("pop ok")
        .expect("frame");
    assert_eq!(popped.message, msg);

    let mut guard = ResumeCursorGuard::new();
    assert_eq!(guard.accept_seq(0), ResumeSeqDecision::RejectZero);
    assert_eq!(guard.accept_seq(1), ResumeSeqDecision::Accept);
    assert!(matches!(
        guard.accept_seq(1),
        ResumeSeqDecision::RejectDuplicate { incoming: 1 }
    ));
}
