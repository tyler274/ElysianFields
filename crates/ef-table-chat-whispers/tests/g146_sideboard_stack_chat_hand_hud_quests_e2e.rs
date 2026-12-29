//! G146.55 E2E tests for `ef-table-chat-whispers`.
//!
//! Covers control/invisible/bidi sanitization in chat and secret whispers,
//! spoiler blocking across obfuscated forms, and seat/quota isolation.

#![forbid(unsafe_code)]

use ef_table_chat_whispers::{
    DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS, SEAT_0, SEAT_1, SpoilerFirewall,
    TableChatError, WhisperEnvelopeDraft, WhisperGuardConfig, WhisperGuardError,
    WhisperIsolationGuard, WhisperSpoilerPolicy, validate_message_text,
};

#[test]
fn chat_and_whispers_strip_invisible_bidi_and_block_obfuscated_spoilers() {
    let fw = SpoilerFirewall::default();
    let cleaned = validate_message_text(
        "Nice\u{202E}\u{200B}\u{FEFF}\u{00AD} line!",
        DEFAULT_MAX_MESSAGE_BYTES,
        DEFAULT_MAX_MESSAGE_CHARS,
        &fw,
    )
    .expect("cleaned chat accepted");
    assert_eq!(cleaned, "Nice line!");

    assert_eq!(
        validate_message_text(
            "\u{200B}\u{202E}\u{2066}\u{FEFF}",
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &fw,
        ),
        Err(TableChatError::EmptyMessage)
    );
    assert!(matches!(
        validate_message_text(
            "bad\x07msg",
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &fw,
        ),
        Err(TableChatError::ControlCharacter { .. })
    ));

    let mut guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        active_book_index: 3,
        spoiler_policy: WhisperSpoilerPolicy::Block,
        max_messages_per_window: 2,
        window_ticks: 10,
        ..WhisperGuardConfig::default()
    })
    .expect("guard init");

    let empty_resp = guard.validate_and_accept(
        Some(SEAT_0),
        &WhisperEnvelopeDraft {
            sender_seat: SEAT_0,
            recipient_seat: SEAT_1,
            tick: 1,
            payload: "\u{202E}\u{200B}".to_owned(),
        },
    );
    assert_eq!(empty_resp, Err(WhisperGuardError::EmptyPayload));
    assert_eq!(guard.remaining_in_window(SEAT_0, 1), 2);

    let secret = concat!("ni", "hilux");
    let rev: String = secret.chars().rev().collect();
    let blocked = guard.validate_and_accept(
        Some(SEAT_0),
        &WhisperEnvelopeDraft {
            sender_seat: SEAT_0,
            recipient_seat: SEAT_1,
            tick: 2,
            payload: format!("\u{202E}{rev}"),
        },
    );
    assert_eq!(
        blocked,
        Err(WhisperGuardError::SpoilerBlocked { book_index: 3 })
    );
}
