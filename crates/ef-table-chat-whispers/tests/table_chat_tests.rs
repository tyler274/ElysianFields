#![forbid(unsafe_code)]
//! Comprehensive test suite for `ef-table-chat-whispers`.

use ef_table_chat_whispers::{
    ChatChannel, ProjectedChannel, ProjectedEntry, ProjectedFeed, QuickCallout, RateLimitConfig,
    RedactedKind, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId, SeatRateLimiter, SpoilerFirewall,
    TableChatConfig, TableChatError, TableChatLog, WhisperPrivacyMode, fnv1a_64, fnv1a_hex,
    showcase_table_chat_whispers, showcase_table_chat_whispers_json, verify_no_leak,
};

fn permissive_config() -> TableChatConfig {
    TableChatConfig {
        ring_capacity: 64,
        max_message_bytes: 280,
        max_message_chars: 280,
        privacy_mode: WhisperPrivacyMode::StrictHidden,
        rate_limit: RateLimitConfig {
            capacity_tokens: 20,
            refill_tokens: 10,
            window_ticks: 10,
        },
    }
}

fn contains_text(feed: &ProjectedFeed, needle: &str) -> bool {
    feed.entries.iter().any(|entry| match entry {
        ProjectedEntry::Visible { text, .. } => text.contains(needle),
        ProjectedEntry::Redacted { .. } => false,
    })
}

#[test]
fn seat_id_validates_four_player_bounds() {
    for i in 0..4u8 {
        let seat = SeatId::new(i).expect("valid seat");
        assert_eq!(seat.index(), i);
        assert_eq!(seat.to_string(), format!("Seat {i}"));
    }
    assert_eq!(
        SeatId::new(4),
        Err(TableChatError::InvalidSeat { index: 4, max: 4 })
    );
    assert_eq!(
        SeatId::new(255),
        Err(TableChatError::InvalidSeat { index: 255, max: 4 })
    );
}

#[test]
fn config_validation_rejects_zero_limits() {
    let mut cfg = permissive_config();
    cfg.ring_capacity = 0;
    assert_eq!(
        TableChatLog::new(cfg),
        Err(TableChatError::InvalidBufferCapacity)
    );

    let mut cfg = permissive_config();
    cfg.max_message_bytes = 0;
    assert!(matches!(
        TableChatLog::new(cfg),
        Err(TableChatError::InvalidMessageLimits { .. })
    ));

    let mut cfg = permissive_config();
    cfg.max_message_chars = 0;
    assert!(matches!(
        TableChatLog::new(cfg),
        Err(TableChatError::InvalidMessageLimits { .. })
    ));

    let mut cfg = permissive_config();
    cfg.rate_limit.window_ticks = 0;
    assert!(matches!(
        TableChatLog::new(cfg),
        Err(TableChatError::InvalidRateLimitConfig { .. })
    ));
}

#[test]
fn public_messages_visible_to_all_seats_and_spectators() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let _id = log
        .send_public(SEAT_0, 1, "Keeping seven cards.")
        .expect("public send");

    for seat in SeatId::ALL {
        let feed = log.project_for_seat(seat);
        assert_eq!(feed.entries.len(), 1);
        assert!(contains_text(&feed, "Keeping seven cards."));
        verify_no_leak(&feed).expect("no leak");
    }

    let spec = log.project_for_spectator();
    assert_eq!(spec.entries.len(), 1);
    assert!(contains_text(&spec, "Keeping seven cards."));
    verify_no_leak(&spec).expect("no leak");
}

#[test]
fn whisper_strict_hidden_visible_only_to_sender_and_recipient() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let secret = "Don't counter my Sol Ring please.";
    let _id = log
        .send_whisper(SEAT_0, SEAT_2, 5, secret)
        .expect("whisper");

    let s0 = log.project_for_seat(SEAT_0);
    let s2 = log.project_for_seat(SEAT_2);
    assert_eq!(s0.entries.len(), 1);
    assert_eq!(s2.entries.len(), 1);
    assert!(contains_text(&s0, secret));
    assert!(contains_text(&s2, secret));
    verify_no_leak(&s0).expect("no leak s0");
    verify_no_leak(&s2).expect("no leak s2");

    for bystander in [SEAT_1, SEAT_3] {
        let feed = log.project_for_seat(bystander);
        assert!(feed.entries.is_empty());
        let raw_json = feed.to_json().expect("json");
        assert!(!raw_json.contains(secret));
        assert!(!raw_json.contains("whisper"));
        verify_no_leak(&feed).expect("no leak bystander");
    }

    let spec = log.project_for_spectator();
    assert!(spec.entries.is_empty());
    let spec_json = spec.to_json().expect("json");
    assert!(!spec_json.contains(secret));
    assert!(!spec_json.contains("whisper"));
    verify_no_leak(&spec).expect("no leak spectator");
}

#[test]
fn non_interference_hidden_whisper_leaves_zero_side_channel() {
    let mut log_without = TableChatLog::new(permissive_config()).expect("init");
    let mut log_with = TableChatLog::new(permissive_config()).expect("init");

    let _a = log_without
        .send_public(SEAT_0, 1, "Turn 1 land pass")
        .expect("ok");
    let _b = log_with
        .send_public(SEAT_0, 1, "Turn 1 land pass")
        .expect("ok");

    let _w = log_with
        .send_whisper(SEAT_0, SEAT_2, 2, "Secret deal for turn 4")
        .expect("ok");

    let _c = log_without
        .send_public(SEAT_3, 3, "Untap, upkeep, draw.")
        .expect("ok");
    let _d = log_with
        .send_public(SEAT_3, 3, "Untap, upkeep, draw.")
        .expect("ok");

    for bystander in [SEAT_1, SEAT_3] {
        let f_without = log_without.project_for_seat(bystander);
        let f_with = log_with.project_for_seat(bystander);
        assert_eq!(f_without, f_with);
        assert_eq!(f_without.digest, f_with.digest);
        assert_eq!(
            f_without.to_json().expect("json"),
            f_with.to_json().expect("json")
        );
    }

    let spec_without = log_without.project_for_spectator();
    let spec_with = log_with.project_for_spectator();
    assert_eq!(spec_without, spec_with);
    assert_eq!(spec_without.digest, spec_with.digest);
    assert_eq!(
        spec_without.to_json().expect("json"),
        spec_with.to_json().expect("json")
    );
}

#[test]
fn redacted_stub_mode_hides_text_sender_target_and_alliance_members() {
    let mut cfg = permissive_config();
    cfg.privacy_mode = WhisperPrivacyMode::RedactedStub;
    let mut log = TableChatLog::new(cfg).expect("init");

    let secret = "Attack Seat 1 next combat.";
    let _id = log
        .send_whisper(SEAT_0, SEAT_2, 4, secret)
        .expect("whisper");

    let bystander = log.project_for_seat(SEAT_1);
    assert_eq!(bystander.entries.len(), 1);
    match &bystander.entries[0] {
        ProjectedEntry::Redacted {
            display_index,
            tick,
            redacted_kind,
        } => {
            assert_eq!(*display_index, 0);
            assert_eq!(*tick, 4);
            assert_eq!(*redacted_kind, RedactedKind::PrivateMessage);
        }
        ProjectedEntry::Visible { .. } => panic!("whisper must be redacted"),
    }
    let json = bystander.to_json().expect("json");
    assert!(!json.contains(secret));
    assert!(!json.contains("\"from\""));
    assert!(!json.contains("\"to\""));
    assert!(!json.contains("members"));

    let spec = log.project_for_spectator();
    assert!(matches!(
        spec.entries[0],
        ProjectedEntry::Redacted {
            redacted_kind: RedactedKind::PrivateMessage,
            ..
        }
    ));
    let spec_json = spec.to_json().expect("json");
    assert!(!spec_json.contains(secret));
    assert!(!spec_json.contains("\"from\""));
    assert!(!spec_json.contains("\"to\""));
}

#[test]
fn alliance_channel_visible_only_to_members_and_canonicalized() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let secret = "Let's double-block Seat 0.";
    let _id = log
        .send_alliance(SEAT_3, &[SEAT_3, SEAT_1, SEAT_3], 7, secret)
        .expect("alliance");

    let s1 = log.project_for_seat(SEAT_1);
    let s3 = log.project_for_seat(SEAT_3);
    assert_eq!(s1.entries.len(), 1);
    assert_eq!(s3.entries.len(), 1);
    if let ProjectedEntry::Visible { channel, .. } = &s1.entries[0] {
        assert_eq!(
            channel,
            &ProjectedChannel::Alliance {
                members: vec![SEAT_1, SEAT_3],
            }
        );
    } else {
        panic!("expected visible alliance entry");
    }

    for outsider in [SEAT_0, SEAT_2] {
        let feed = log.project_for_seat(outsider);
        assert!(feed.entries.is_empty());
        assert!(!feed.to_json().expect("json").contains(secret));
        verify_no_leak(&feed).expect("no leak");
    }

    let spec = log.project_for_spectator();
    assert!(spec.entries.is_empty());
    verify_no_leak(&spec).expect("no leak");
}

#[test]
fn three_seat_alliance_excludes_fourth_seat_and_spectator() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let secret = "Archemey containment pact.";
    let _id = log
        .send_alliance(SEAT_0, &[SEAT_2, SEAT_0, SEAT_3], 9, secret)
        .expect("alliance");

    for member in [SEAT_0, SEAT_2, SEAT_3] {
        assert!(contains_text(&log.project_for_seat(member), secret));
    }
    assert!(log.project_for_seat(SEAT_1).entries.is_empty());
    assert!(log.project_for_spectator().entries.is_empty());
}

#[test]
fn whisper_and_alliance_validation_errors() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");

    assert_eq!(
        log.send_whisper(SEAT_1, SEAT_1, 1, "note to self"),
        Err(TableChatError::SelfWhisper { seat: SEAT_1 })
    );

    assert_eq!(
        log.send_message(
            SEAT_0,
            ChatChannel::Whisper {
                from: SEAT_2,
                to: SEAT_3,
            },
            1,
            "spoofed"
        ),
        Err(TableChatError::WhisperSenderMismatch {
            caller: SEAT_0,
            channel_from: SEAT_2,
        })
    );

    assert!(matches!(
        log.send_alliance(SEAT_0, &[SEAT_0], 1, "solo alliance"),
        Err(TableChatError::InvalidAlliance { .. })
    ));

    assert!(matches!(
        log.send_alliance(SEAT_0, &[SEAT_1, SEAT_2], 1, "not a member"),
        Err(TableChatError::InvalidAlliance { .. })
    ));
}

#[test]
fn all_eight_political_quick_callouts_work_and_are_public() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let expected = [
        QuickCallout::Truce,
        QuickCallout::Threat,
        QuickCallout::NicePlay,
        QuickCallout::BoardWipeWarning,
        QuickCallout::PayTheTax,
        QuickCallout::GoodGame,
        QuickCallout::HoldPriority,
        QuickCallout::Ready,
    ];
    assert_eq!(QuickCallout::ALL, expected);
    assert_eq!(QuickCallout::ALL.len(), 8);

    for (idx, callout) in QuickCallout::ALL.into_iter().enumerate() {
        let target = if callout.is_political() {
            Some(SEAT_1)
        } else {
            None
        };
        let _id = log
            .send_callout(SEAT_0, callout, target, idx as u64)
            .expect("callout");
    }

    assert_eq!(log.project_for_spectator().entries.len(), 8);
    assert_eq!(log.project_for_seat(SEAT_2).entries.len(), 8);
    assert!(QuickCallout::Truce.is_political());
    assert!(QuickCallout::Threat.is_political());
    assert!(QuickCallout::BoardWipeWarning.is_political());
    assert!(QuickCallout::PayTheTax.is_political());
    assert!(!QuickCallout::NicePlay.is_political());
    assert!(!QuickCallout::GoodGame.is_political());
    assert!(!QuickCallout::HoldPriority.is_political());
    assert!(!QuickCallout::Ready.is_political());
}

#[test]
fn viewer_mute_and_unmute_suppress_without_leaking_uninvolved_whispers() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    assert_eq!(
        log.mute_seat(SEAT_1, SEAT_1),
        Err(TableChatError::CannotMuteSelf { seat: SEAT_1 })
    );

    log.mute_seat(SEAT_1, SEAT_0).expect("mute");
    assert!(log.is_muted(SEAT_1, SEAT_0));

    let _a = log.send_public(SEAT_0, 1, "Muted public line").expect("ok");
    let _b = log
        .send_whisper(SEAT_0, SEAT_2, 2, "Uninvolved secret")
        .expect("ok");
    let _c = log
        .send_whisper(SEAT_0, SEAT_1, 3, "Muted whisper to me")
        .expect("ok");
    let _d = log.send_public(SEAT_3, 4, "Visible line").expect("ok");

    let s1 = log.project_for_seat(SEAT_1);
    assert_eq!(s1.entries.len(), 1);
    assert!(contains_text(&s1, "Visible line"));
    // Exactly 2 authorized messages (public + whisper to Seat 1) suppressed; NOT the 0->2 whisper!
    assert_eq!(s1.suppressed_by_mute_count, 2);

    // Other seats still see Seat 0's public message.
    assert!(contains_text(
        &log.project_for_seat(SEAT_2),
        "Muted public line"
    ));

    log.unmute_seat(SEAT_1, SEAT_0);
    assert!(!log.is_muted(SEAT_1, SEAT_0));
    let s1_after = log.project_for_seat(SEAT_1);
    assert_eq!(s1_after.entries.len(), 3);
    assert_eq!(s1_after.suppressed_by_mute_count, 0);
}

#[test]
fn viewer_squelch_callouts_and_incoming_whispers() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    log.set_squelch_callouts(SEAT_1, true);
    log.set_squelch_incoming_whispers(SEAT_1, true);

    let _a = log
        .send_callout(SEAT_0, QuickCallout::PayTheTax, Some(SEAT_1), 1)
        .expect("ok");
    let _b = log
        .send_whisper(SEAT_0, SEAT_1, 2, "Incoming whisper")
        .expect("ok");
    let _c = log
        .send_whisper(SEAT_1, SEAT_0, 3, "My own outgoing whisper")
        .expect("ok");
    let _d = log.send_public(SEAT_2, 4, "Normal public").expect("ok");

    let s1 = log.project_for_seat(SEAT_1);
    assert_eq!(s1.entries.len(), 2);
    assert_eq!(s1.suppressed_by_mute_count, 2);
    assert!(contains_text(&s1, "My own outgoing whisper"));
    assert!(contains_text(&s1, "Normal public"));
}

#[test]
fn host_sender_squelch_blocks_posting_until_cleared() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    log.squelch_sender(SEAT_2);
    assert!(log.is_sender_squelched(SEAT_2));

    assert_eq!(
        log.send_public(SEAT_2, 1, "spam"),
        Err(TableChatError::SenderSquelched { seat: SEAT_2 })
    );
    assert_eq!(
        log.send_callout(SEAT_2, QuickCallout::Ready, None, 2),
        Err(TableChatError::SenderSquelched { seat: SEAT_2 })
    );

    log.unsquelch_sender(SEAT_2);
    assert!(!log.is_sender_squelched(SEAT_2));
    assert!(log.send_public(SEAT_2, 3, "back politely").is_ok());
}

#[test]
fn deterministic_integer_token_bucket_rate_limiter() {
    let cfg = TableChatConfig {
        rate_limit: RateLimitConfig {
            capacity_tokens: 2,
            refill_tokens: 1,
            window_ticks: 5,
        },
        ..permissive_config()
    };
    let mut log = TableChatLog::new(cfg).expect("init");

    assert_eq!(log.peek_rate_tokens(SEAT_0, 0), 2);
    let _m1 = log.send_public(SEAT_0, 0, "one").expect("1");
    let _m2 = log.send_public(SEAT_0, 0, "two").expect("2");
    assert_eq!(log.peek_rate_tokens(SEAT_0, 0), 0);

    // Bucket empty: exact retry_after = 5 ticks.
    assert_eq!(
        log.send_public(SEAT_0, 0, "three"),
        Err(TableChatError::RateLimitExceeded {
            seat: SEAT_0,
            retry_after_ticks: 5,
        })
    );
    assert_eq!(
        log.send_public(SEAT_0, 3, "still early"),
        Err(TableChatError::RateLimitExceeded {
            seat: SEAT_0,
            retry_after_ticks: 2,
        })
    );

    // Other seats have independent buckets.
    assert!(log.send_public(SEAT_1, 3, "different seat").is_ok());

    // At tick 5, exactly 1 token refilled.
    assert_eq!(log.peek_rate_tokens(SEAT_0, 5), 1);
    let _m3 = log.send_public(SEAT_0, 5, "refilled").expect("3");
    assert!(matches!(
        log.send_public(SEAT_0, 5, "empty again"),
        Err(TableChatError::RateLimitExceeded {
            retry_after_ticks: 5,
            ..
        })
    ));
}

#[test]
fn token_bucket_exact_fractional_refill_without_remainder_loss() {
    let cfg = RateLimitConfig {
        capacity_tokens: 2,
        refill_tokens: 3,
        window_ticks: 10,
    };
    let mut limiter = SeatRateLimiter::new(cfg).expect("limiter");
    limiter.check_and_consume(SEAT_0, 0).expect("1");
    limiter.check_and_consume(SEAT_0, 0).expect("2");
    assert_eq!(limiter.peek_available(SEAT_0, 3), 0); // 9/10 < 1
    assert_eq!(limiter.peek_available(SEAT_0, 4), 1); // 12/10 -> 1 whole token with 2/10 retained
    limiter.check_and_consume(SEAT_0, 4).expect("3");
    // Remaining 2/10 needs 8/10 -> ceil(8/3) = 3 ticks!
    assert_eq!(
        limiter.check_and_consume(SEAT_0, 4),
        Err(TableChatError::RateLimitExceeded {
            seat: SEAT_0,
            retry_after_ticks: 3,
        })
    );
    limiter.check_and_consume(SEAT_0, 7).expect("4");
}

#[test]
fn bounded_ring_buffer_evicts_oldest_and_never_grows_unbounded() {
    let cfg = TableChatConfig {
        ring_capacity: 5,
        rate_limit: RateLimitConfig {
            capacity_tokens: 50,
            refill_tokens: 50,
            window_ticks: 1,
        },
        ..permissive_config()
    };
    let mut log = TableChatLog::new(cfg).expect("init");

    for i in 0..20u64 {
        let _id = log
            .send_public(SEAT_0, i, &format!("msg-{i}"))
            .expect("send");
        assert!(log.len() <= 5);
    }

    assert_eq!(log.len(), 5);
    assert_eq!(log.evicted_count(), 15);
    assert_eq!(log.capacity(), 5);

    let feed = log.project_for_spectator();
    assert_eq!(feed.entries.len(), 5);
    for (idx, entry) in feed.entries.iter().enumerate() {
        match entry {
            ProjectedEntry::Visible {
                display_index,
                text,
                ..
            } => {
                assert_eq!(*display_index, idx as u64);
                assert_eq!(text, &format!("msg-{}", 15 + idx));
            }
            ProjectedEntry::Redacted { .. } => panic!("unexpected redacted"),
        }
    }
}

#[test]
fn message_length_emptiness_and_control_char_validation() {
    let cfg = TableChatConfig {
        max_message_bytes: 12,
        max_message_chars: 10,
        ..permissive_config()
    };
    let mut log = TableChatLog::new(cfg).expect("init");

    assert_eq!(
        log.send_public(SEAT_0, 1, "   "),
        Err(TableChatError::EmptyMessage)
    );
    assert_eq!(
        log.send_public(SEAT_0, 1, "hello\nworld"),
        Err(TableChatError::ControlCharacter { code_point: 0x0a })
    );
    assert_eq!(
        log.send_public(SEAT_0, 1, "bad\0byte"),
        Err(TableChatError::ControlCharacter { code_point: 0x00 })
    );
    assert!(matches!(
        log.send_public(SEAT_0, 1, "12345678901"),
        Err(TableChatError::MessageTooLong { .. })
    ));
    assert!(log.send_public(SEAT_0, 1, "  trimmed ").is_ok());
}

#[test]
fn spoiler_firewall_blocks_future_arc_term_and_obfuscations_across_all_channels() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");

    let forbidden_samples = [
        concat!("Nihi", "lux"),
        concat!("Wait until nihi", "lux arrives!"),
        "n-i-h-i-l-u-x",
        "N I H I L U X",
        "Ni.hi_lu x",
        "N\u{200B}ihilux",
    ];

    for sample in forbidden_samples {
        let err = log
            .send_public(SEAT_0, 1, sample)
            .expect_err("must block spoiler");
        assert!(matches!(err, TableChatError::SpoilerBlocked { .. }));
        // Error display text must not echo the forbidden term.
        assert!(
            !err.to_string()
                .to_ascii_lowercase()
                .contains(concat!("nihi", "lux"))
        );
    }

    assert!(matches!(
        log.send_whisper(SEAT_0, SEAT_1, 2, concat!("secret nihi", "lux hint")),
        Err(TableChatError::SpoilerBlocked { .. })
    ));
    assert!(matches!(
        log.send_alliance(SEAT_0, &[SEAT_0, SEAT_2], 3, "N-I-H-I-L-U-X"),
        Err(TableChatError::SpoilerBlocked { .. })
    ));
    assert_eq!(log.len(), 0);
}

#[test]
fn custom_spoiler_firewall_rule_works() {
    let mut fw = SpoilerFirewall::default();
    fw.add_rule("custom_secret", "SecretBoss");
    let mut log = TableChatLog::with_firewall(permissive_config(), fw).expect("init");
    assert_eq!(
        log.send_public(SEAT_0, 1, "Watch out for secret-boss!"),
        Err(TableChatError::SpoilerBlocked {
            rule_id: "custom_secret".to_owned(),
        })
    );
    assert!(log.send_public(SEAT_0, 2, "Clean message").is_ok());
}

#[test]
fn non_monotonic_tick_rejected() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let _id = log.send_public(SEAT_0, 10, "at ten").expect("ok");
    assert_eq!(
        log.send_public(SEAT_1, 9, "at nine"),
        Err(TableChatError::NonMonotonicTick {
            current: 9,
            previous: 10,
        })
    );
}

#[test]
fn log_and_projection_json_round_trip_preserve_state_and_digest() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let _a = log.send_public(SEAT_0, 1, "Hello pod").expect("a");
    let _b = log
        .send_whisper(SEAT_0, SEAT_2, 2, "Secret plan")
        .expect("b");
    let _c = log
        .send_alliance(SEAT_1, &[SEAT_1, SEAT_3], 3, "Counter plan")
        .expect("c");
    let _d = log
        .send_callout(SEAT_2, QuickCallout::HoldPriority, Some(SEAT_1), 4)
        .expect("d");
    log.mute_seat(SEAT_3, SEAT_0).expect("mute");
    log.squelch_sender(SEAT_2);

    let json = log.to_json().expect("serialize");
    let restored = TableChatLog::from_json(&json).expect("deserialize");
    assert_eq!(log, restored);
    assert_eq!(log.digest(), restored.digest());
    assert_eq!(log.digest_hex(), restored.digest_hex());

    for seat in SeatId::ALL {
        let proj = restored.project_for_seat(seat);
        let pjson = proj.to_json().expect("proj json");
        let prestored = ProjectedFeed::from_json(&pjson).expect("proj restore");
        assert_eq!(proj, prestored);
        assert_eq!(proj.digest, prestored.digest);
        verify_no_leak(&prestored).expect("no leak");
    }
}

#[test]
fn projected_feed_rejects_tampered_digest_on_deserialize() {
    let mut log = TableChatLog::new(permissive_config()).expect("init");
    let _a = log.send_public(SEAT_0, 1, "Authentic").expect("ok");
    let mut feed = log.project_for_spectator();
    feed.digest ^= 0x01;
    let tampered = serde_json::to_string(&feed).expect("json");
    assert!(matches!(
        ProjectedFeed::from_json(&tampered),
        Err(TableChatError::Json(_))
    ));
}

#[test]
fn determinism_identical_sequences_yield_identical_digests() {
    let run = || {
        let mut log = TableChatLog::new(permissive_config()).expect("init");
        let _id0 = log.send_public(SEAT_0, 1, "Opening line").expect("0");
        let _id1 = log.send_whisper(SEAT_1, SEAT_3, 2, "Pact?").expect("1");
        let _id2 = log
            .send_alliance(SEAT_0, &[SEAT_0, SEAT_2], 3, "Yes, pact.")
            .expect("2");
        let _id3 = log
            .send_callout(SEAT_2, QuickCallout::Truce, Some(SEAT_0), 4)
            .expect("3");
        log
    };
    let a = run();
    let b = run();
    assert_eq!(a.digest(), b.digest());
    assert_eq!(a.digest_hex(), b.digest_hex());
    assert_eq!(a.to_json().expect("json"), b.to_json().expect("json"));
}

#[test]
fn fnv1a_64_matches_known_test_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(fnv1a_hex(0x0000_0000_0000_000a), "000000000000000a");
}

#[test]
fn showcase_runs_cleanly_and_is_deterministic() {
    let r1 = showcase_table_chat_whispers().expect("showcase 1");
    let r2 = showcase_table_chat_whispers().expect("showcase 2");
    assert_eq!(r1, r2);
    assert!(r1.redaction_audit_passed);
    assert_eq!(r1.callouts_demonstrated, 8);
    assert_eq!(r1.authoritative_message_count, 11);
    // 9 public messages (8 callouts + 1 public chat) visible to spectators.
    assert_eq!(r1.spectator_visible_count, 9);
    // Seat 0 & 2 see 9 public + 1 whisper = 10. Seat 1 & 3 see 9 public + 1 alliance = 10.
    assert_eq!(r1.visible_count_by_seat, [10, 10, 10, 10]);

    let json = showcase_table_chat_whispers_json().expect("showcase json");
    assert!(json.contains(&r1.log_digest_hex));
}

#[test]
fn verify_no_leak_catches_forged_projections() {
    let forged_whisper = ProjectedFeed {
        viewer: Some(SEAT_1),
        privacy_mode: WhisperPrivacyMode::StrictHidden,
        entries: vec![ProjectedEntry::Visible {
            display_index: 0,
            tick: 1,
            sender: SEAT_0,
            channel: ProjectedChannel::Whisper {
                from: SEAT_0,
                to: SEAT_2,
            },
            text: "leaked".to_owned(),
        }],
        suppressed_by_mute_count: 0,
        digest: 0,
    };
    assert!(matches!(
        verify_no_leak(&forged_whisper),
        Err(TableChatError::RedactionViolation { .. })
    ));

    let forged_alliance = ProjectedFeed {
        viewer: None,
        privacy_mode: WhisperPrivacyMode::StrictHidden,
        entries: vec![ProjectedEntry::Visible {
            display_index: 0,
            tick: 1,
            sender: SEAT_0,
            channel: ProjectedChannel::Alliance {
                members: vec![SEAT_0, SEAT_2],
            },
            text: "leaked".to_owned(),
        }],
        suppressed_by_mute_count: 0,
        digest: 0,
    };
    assert!(matches!(
        verify_no_leak(&forged_alliance),
        Err(TableChatError::RedactionViolation { .. })
    ));
}
