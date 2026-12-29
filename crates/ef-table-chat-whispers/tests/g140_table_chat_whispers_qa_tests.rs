#![forbid(unsafe_code)]

use ef_table_chat_whispers::{
    ChatChannel, DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS, QuickCallout,
    RateLimitConfig, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId, SpoilerFirewall, TableChatConfig,
    TableChatError, TableChatLog, TableChatShowcaseReport, WhisperPrivacyMode,
    is_sender_binding_valid, is_whisper_recipient_authorized, showcase_table_chat_whispers,
    showcase_table_chat_whispers_json, validate_message_text, verify_no_leak,
};

#[test]
fn whisper_and_alliance_isolation_and_non_participant_redaction() {
    let mut log = TableChatLog::new(TableChatConfig::default()).expect("default chat log");
    log.set_privacy_mode(WhisperPrivacyMode::StrictHidden);

    let whisper_secret = "CANARY_WHISPER_0_TO_2";
    let alliance_secret = "CANARY_ALLIANCE_0_AND_1";
    let public_msg = "Public board truce offer.";

    let _ = log.send_public(SEAT_0, 1, public_msg).expect("public");
    let _ = log
        .send_whisper(SEAT_0, SEAT_2, 2, whisper_secret)
        .expect("whisper");
    let _ = log
        .send_alliance(SEAT_0, &[SEAT_0, SEAT_1], 3, alliance_secret)
        .expect("alliance");

    let feed_0 = log.project_for_seat(SEAT_0);
    let feed_1 = log.project_for_seat(SEAT_1);
    let feed_2 = log.project_for_seat(SEAT_2);
    let feed_3 = log.project_for_seat(SEAT_3);
    let feed_spec = log.project_for_spectator();

    for feed in [&feed_0, &feed_1, &feed_2, &feed_3, &feed_spec] {
        verify_no_leak(feed).expect("zero unauthorized leak");
    }

    let dump = |feed: &ef_table_chat_whispers::ProjectedFeed| -> String {
        serde_json::to_string(feed).expect("serialize projected feed")
    };
    let (d0, d1, d2, d3, ds) = (
        dump(&feed_0),
        dump(&feed_1),
        dump(&feed_2),
        dump(&feed_3),
        dump(&feed_spec),
    );
    for text in [&d0, &d1, &d2, &d3, &ds] {
        assert!(text.contains(public_msg));
    }
    assert!(d0.contains(whisper_secret));
    assert!(d2.contains(whisper_secret));
    assert!(!d1.contains(whisper_secret));
    assert!(!d3.contains(whisper_secret));
    assert!(!ds.contains(whisper_secret));

    assert!(d0.contains(alliance_secret));
    assert!(d1.contains(alliance_secret));
    assert!(!d2.contains(alliance_secret));
    assert!(!d3.contains(alliance_secret));
    assert!(!ds.contains(alliance_secret));

    assert!(!is_sender_binding_valid(false, 0, 0));
    assert!(!is_sender_binding_valid(true, 0, 1));
    assert!(is_sender_binding_valid(true, 0, 0));
    assert!(is_whisper_recipient_authorized(0, 2, true, 0));
    assert!(is_whisper_recipient_authorized(0, 2, true, 2));
    assert!(!is_whisper_recipient_authorized(0, 2, true, 3));
    assert!(!is_whisper_recipient_authorized(0, 2, false, 0));

    assert_eq!(
        log.send_whisper(SEAT_1, SEAT_1, 4, "Self talk"),
        Err(TableChatError::SelfWhisper { seat: SEAT_1 })
    );
    assert_eq!(
        log.send_message(
            SEAT_1,
            ChatChannel::Whisper {
                from: SEAT_0,
                to: SEAT_2,
            },
            5,
            "Spoofed",
        ),
        Err(TableChatError::WhisperSenderMismatch {
            caller: SEAT_1,
            channel_from: SEAT_0,
        })
    );
    assert!(matches!(
        log.send_alliance(SEAT_0, &[SEAT_0], 6, "Solo"),
        Err(TableChatError::InvalidAlliance { .. })
    ));
}

#[test]
fn message_length_control_char_spoiler_and_rate_limit_bounds() {
    assert!(matches!(
        SeatId::new(4),
        Err(TableChatError::InvalidSeat { index: 4, max: 4 })
    ));

    let firewall = SpoilerFirewall::with_rules(vec![ef_table_chat_whispers::SpoilerRule::new(
        "early_arc_gate",
        &["ni", "hilux"].concat(),
    )]);
    assert_eq!(
        validate_message_text(
            "   ",
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &firewall
        ),
        Err(TableChatError::EmptyMessage)
    );
    let too_long = "x".repeat(DEFAULT_MAX_MESSAGE_BYTES + 1);
    assert!(matches!(
        validate_message_text(
            &too_long,
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &firewall,
        ),
        Err(TableChatError::MessageTooLong { .. })
    ));
    assert!(matches!(
        validate_message_text(
            "bad\x07bell",
            DEFAULT_MAX_MESSAGE_BYTES,
            DEFAULT_MAX_MESSAGE_CHARS,
            &firewall,
        ),
        Err(TableChatError::ControlCharacter { .. })
    ));

    let probe = ["ni", "hilux"].concat();
    let blocked = validate_message_text(
        &format!("Remember {probe}."),
        DEFAULT_MAX_MESSAGE_BYTES,
        DEFAULT_MAX_MESSAGE_CHARS,
        &firewall,
    )
    .expect_err("spoiler term must be rejected");
    assert!(matches!(blocked, TableChatError::SpoilerBlocked { .. }));
    assert!(!blocked.to_string().to_ascii_lowercase().contains(&probe));

    let cfg = TableChatConfig {
        rate_limit: RateLimitConfig {
            capacity_tokens: 2,
            refill_tokens: 1,
            window_ticks: 10,
        },
        ..TableChatConfig::default()
    };
    let mut log = TableChatLog::new(cfg).expect("rate-limited log");
    let _ = log.send_public(SEAT_0, 0, "One").expect("msg 1");
    let _ = log.send_public(SEAT_0, 0, "Two").expect("msg 2");
    assert!(log.send_public(SEAT_0, 0, "Three").is_err());
    let _ = log
        .send_public(SEAT_0, 10, "Refilled")
        .expect("refilled msg");
}

#[test]
fn log_determinism_json_roundtrip_and_showcase_digest() {
    let build_log = || {
        let mut log = TableChatLog::new(TableChatConfig::default()).expect("log");
        let _ = log.send_public(SEAT_0, 1, "Pass turn.").expect("pub");
        let _ = log
            .send_whisper(SEAT_0, SEAT_2, 2, "Hold removal.")
            .expect("whisper");
        let _ = log
            .send_callout(SEAT_1, QuickCallout::Truce, Some(SEAT_3), 3)
            .expect("callout");
        log
    };

    let la = build_log();
    let lb = build_log();
    assert_eq!(la.digest(), lb.digest());
    assert_eq!(la.digest_hex(), lb.digest_hex());
    assert_ne!(la.digest(), 0);

    let json = la.to_json().expect("serialize log");
    assert!(json.is_ascii());
    let restored = TableChatLog::from_json(&json).expect("deserialize log");
    assert_eq!(restored.digest(), la.digest());
    assert_eq!(restored.len(), la.len());

    let sc_a = showcase_table_chat_whispers().expect("showcase a");
    let sc_b = showcase_table_chat_whispers().expect("showcase b");
    assert_eq!(sc_a, sc_b);
    let sc_json_a = showcase_table_chat_whispers_json().expect("showcase json a");
    let sc_json_b = showcase_table_chat_whispers_json().expect("showcase json b");
    assert!(sc_json_a.is_ascii());
    assert_eq!(sc_json_a, sc_json_b);
    let sc_back: TableChatShowcaseReport =
        serde_json::from_str(&sc_json_a).expect("deserialize showcase");
    assert_eq!(sc_back, sc_a);
}
