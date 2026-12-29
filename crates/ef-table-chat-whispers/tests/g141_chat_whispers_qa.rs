#![forbid(unsafe_code)]
//! QA tests for confusable/leetspeak spoiler blocking, rate-limit `retry_after_ticks`
//! guards, sender/recipient isolation, and private whisper redaction in
//! `ef-table-chat-whispers`.

use ef_table_chat_whispers::{
    RateLimitConfig, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SpoilerFirewall, TableChatConfig,
    TableChatError, TableChatLog, TokenBucket, WhisperPrivacyMode, normalize_obfuscated_text,
    verify_no_leak,
};

#[test]
fn spoiler_firewall_and_normalizer_block_obfuscated_gated_tokens() {
    let fw = SpoilerFirewall::default();
    let gated = concat!("nihi", "lux");

    // Direct, separated, leetspeak, and zero-width obfuscated forms all fail closed.
    let zero_width = format!("{}\u{200B}{}", &gated[..3], &gated[3..]);
    let mixed_leet = concat!("n1h1", "_l u x");
    let spaced = concat!("N I H I", " L U X");
    for payload in [gated, zero_width.as_str(), mixed_leet, spaced] {
        assert!(
            matches!(
                fw.check(payload),
                Err(TableChatError::SpoilerBlocked { .. })
            ),
            "expected SpoilerBlocked for obfuscated payload"
        );
    }

    let normalized = normalize_obfuscated_text(mixed_leet);
    assert!(normalized.contains(gated));

    // Normal Commander banter passes cleanly.
    assert!(fw.check("Nice topdeck! Passing priority.").is_ok());
}

#[test]
fn private_whispers_are_strictly_redacted_and_zero_leak_holds() {
    let mut log = TableChatLog::new(TableChatConfig::default()).expect("default chat log");
    log.set_privacy_mode(WhisperPrivacyMode::StrictHidden);

    let secret = "top-secret-alliance-plan";
    let _ = log
        .send_whisper(SEAT_0, SEAT_1, 1, secret)
        .expect("seat 0 whispers seat 1");
    let _ = log
        .send_alliance(SEAT_0, &[SEAT_0, SEAT_1], 2, "hold-removal-for-seat-2")
        .expect("alliance chat");

    // Sender and recipient see the whisper; bystanders and spectators see zero leaked text.
    let s0 = log.project_for_seat(SEAT_0);
    let s1 = log.project_for_seat(SEAT_1);
    let s2 = log.project_for_seat(SEAT_2);
    let s3 = log.project_for_seat(SEAT_3);
    let spec = log.project_for_spectator();

    assert!(s0.entries.len() == 2);
    assert!(s1.entries.len() == 2);
    assert!(s2.entries.is_empty());
    assert!(s3.entries.is_empty());
    assert!(spec.entries.is_empty());

    assert!(verify_no_leak(&s2).is_ok());
    assert!(verify_no_leak(&s3).is_ok());
    assert!(verify_no_leak(&spec).is_ok());
    let s2_json = serde_json::to_string(&s2).expect("s2 json");
    let s3_json = serde_json::to_string(&s3).expect("s3 json");
    let spec_json = serde_json::to_string(&spec).expect("spec json");
    for serialized in [&s2_json, &s3_json, &spec_json] {
        assert!(!serialized.contains(secret));
        assert!(!serialized.contains("hold-removal-for-seat-2"));
    }

    // Non-monotonic ticks fail closed.
    assert!(matches!(
        log.send_whisper(SEAT_0, SEAT_1, 1, "backwards"),
        Err(TableChatError::NonMonotonicTick {
            current: 1,
            previous: 2,
        })
    ));
}

#[test]
fn token_bucket_retry_after_ticks_guards_zero_refill_and_window_bounds() {
    let zero_refill = RateLimitConfig {
        capacity_tokens: 3,
        refill_tokens: 0,
        window_ticks: 10,
    };
    let depleted = TokenBucket {
        tokens_scaled: 0,
        last_tick: 5,
    };
    assert_eq!(depleted.retry_after_ticks(&zero_refill), u64::MAX);

    let zero_window = RateLimitConfig {
        capacity_tokens: 3,
        refill_tokens: 1,
        window_ticks: 0,
    };
    assert!(zero_window.validate().is_err());
    assert_eq!(depleted.available_whole_tokens(&zero_window), 0);
    assert_eq!(depleted.retry_after_ticks(&zero_window), 0);

    let normal = RateLimitConfig {
        capacity_tokens: 2,
        refill_tokens: 1,
        window_ticks: 5,
    };
    assert!(depleted.retry_after_ticks(&normal) > 0);
}
