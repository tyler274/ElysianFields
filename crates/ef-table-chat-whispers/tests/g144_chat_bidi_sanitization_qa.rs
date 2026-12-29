#![forbid(unsafe_code)]

use ef_table_chat_whispers::{
    DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS, SEAT_0, SEAT_1, SpoilerFirewall,
    TableChatError, WhisperEnvelopeDraft, WhisperGuardConfig, WhisperGuardError,
    WhisperIsolationGuard, WhisperSpoilerPolicy, validate_message_text,
};

#[test]
fn g144_validate_message_text_strips_bidi_and_preserves_spoiler_blocking() {
    let fw = SpoilerFirewall::default();
    let dirty = "GG\u{202E}\u{2066}\u{200B}\u{00AD}\u{2060}\u{061C}\u{180E}\u{FEFF} wp!";
    let cleaned = validate_message_text(
        dirty,
        DEFAULT_MAX_MESSAGE_BYTES,
        DEFAULT_MAX_MESSAGE_CHARS,
        &fw,
    )
    .expect("non-spoiler message accepted with bidi/invisible stripped");
    assert_eq!(cleaned, "GG wp!");

    // Pure invisible/bidi message fails closed as EmptyMessage.
    assert_eq!(
        validate_message_text(
            "\u{202E}\u{200B}\u{FEFF}\u{2066}\u{2069}",
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &fw,
        ),
        Err(TableChatError::EmptyMessage)
    );

    // Spoiler obfuscated with ZWSP still triggers SpoilerBlocked (not dropped or accepted).
    let spoiler = format!("N\u{200B}{}", concat!("ihi", "lux"));
    assert!(matches!(
        validate_message_text(
            &spoiler,
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &fw,
        ),
        Err(TableChatError::SpoilerBlocked { .. })
    ));
}

#[test]
fn g144_whisper_guard_strips_bidi_without_charging_quota_on_empty() {
    let mut guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        active_book_index: 4,
        spoiler_policy: WhisperSpoilerPolicy::Block,
        max_messages_per_window: 2,
        window_ticks: 10,
        ..WhisperGuardConfig::default()
    })
    .expect("guard init");

    // Invisible-only whisper fails closed as EmptyPayload without consuming quota.
    let invis = WhisperEnvelopeDraft {
        sender_seat: SEAT_0,
        recipient_seat: SEAT_1,
        tick: 1,
        payload: "\u{202E}\u{200B}\u{00AD}\u{FEFF}".to_owned(),
    };
    assert_eq!(
        guard.validate_and_accept(Some(SEAT_0), &invis),
        Err(WhisperGuardError::EmptyPayload)
    );
    assert_eq!(guard.remaining_in_window(SEAT_0, 1), 2);

    // Valid whisper with embedded bidi/invisible chars is cleaned before digesting/storing.
    let dirty = WhisperEnvelopeDraft {
        sender_seat: SEAT_0,
        recipient_seat: SEAT_1,
        tick: 2,
        payload: "Tru\u{202E}\u{200B}\u{2060}ce?".to_owned(),
    };
    let accepted = guard
        .validate_and_accept(Some(SEAT_0), &dirty)
        .expect("cleaned whisper accepted");
    assert_eq!(accepted.payload, "Truce?");
    assert!(!accepted.spoiler_scrubbed);
    assert_eq!(guard.remaining_in_window(SEAT_0, 2), 1);

    // Spoiler-obfuscated bidi token still fails closed under Block policy.
    let token = concat!("ni", "hilux");
    let bidi_spoiler = format!("\u{202E}{}", token.chars().rev().collect::<String>());
    let blocked = guard.validate_and_accept(
        Some(SEAT_0),
        &WhisperEnvelopeDraft {
            sender_seat: SEAT_0,
            recipient_seat: SEAT_1,
            tick: 3,
            payload: bidi_spoiler,
        },
    );
    assert_eq!(
        blocked,
        Err(WhisperGuardError::SpoilerBlocked { book_index: 4 })
    );
}
