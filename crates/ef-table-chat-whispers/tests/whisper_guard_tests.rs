//! Integration tests for whisper recipient isolation, anti-spoof sender seat binding,
//! Book 1-4B spoiler firewall scrub parity, and pure-integer fixed-window rate limits.

use ef_core::spoiler_norm::SPOILER_SCRUB_MARKER;
use ef_table_chat_whispers::{
    SEAT_0, SEAT_1, SEAT_2, SEAT_3, ValidatedWhisperEnvelope, WhisperEnvelopeDraft,
    WhisperGuardConfig, WhisperGuardError, WhisperIsolationGuard, WhisperSpoilerPolicy,
    eval_window_step, is_sender_binding_valid, is_whisper_recipient_authorized,
    project_whisper_for_viewer,
};

fn draft(
    sender: ef_table_chat_whispers::SeatId,
    recipient: ef_table_chat_whispers::SeatId,
    tick: u64,
    payload: &str,
) -> WhisperEnvelopeDraft {
    WhisperEnvelopeDraft {
        sender_seat: sender,
        recipient_seat: recipient,
        tick,
        payload: payload.to_owned(),
    }
}

#[test]
fn recipient_isolation_hides_payload_and_metadata_from_others_and_spectators() {
    let mut guard =
        WhisperIsolationGuard::new(WhisperGuardConfig::default()).expect("default config");
    let env = guard
        .validate_and_accept(
            Some(SEAT_0),
            &draft(SEAT_0, SEAT_2, 10, "Hold removal for Seat 1 commander"),
        )
        .expect("accepted whisper");

    let p_sender = guard.project_for_viewer(&env, Some(SEAT_0));
    let p_target = guard.project_for_viewer(&env, Some(SEAT_2));
    let p_other_1 = guard.project_for_viewer(&env, Some(SEAT_1));
    let p_other_3 = guard.project_for_viewer(&env, Some(SEAT_3));
    let p_spec = guard.project_for_viewer(&env, None);

    assert!(p_sender.visible && p_sender.exposes_payload());
    assert_eq!(
        p_sender.payload.as_deref(),
        Some("Hold removal for Seat 1 commander")
    );
    assert_eq!(p_sender.sender_seat, Some(SEAT_0));
    assert_eq!(p_sender.recipient_seat, Some(SEAT_2));

    assert!(p_target.visible && p_target.exposes_payload());
    assert_eq!(p_target.payload, p_sender.payload);

    for hidden in [p_other_1, p_other_3, p_spec] {
        assert!(!hidden.visible);
        assert!(!hidden.exposes_payload());
        assert_eq!(hidden.payload, None);
        assert_eq!(hidden.sender_seat, None);
        assert_eq!(hidden.recipient_seat, None);
        assert!(!hidden.spoiler_scrubbed);
    }

    assert!(is_whisper_recipient_authorized(0, 2, true, 0));
    assert!(is_whisper_recipient_authorized(0, 2, true, 2));
    assert!(!is_whisper_recipient_authorized(0, 2, true, 1));
    assert!(!is_whisper_recipient_authorized(0, 2, true, 3));
    assert!(!is_whisper_recipient_authorized(0, 2, false, 0));
    assert!(!is_whisper_recipient_authorized(0, 2, true, 4));
}

#[test]
fn anti_spoof_sender_binding_rejects_forged_and_unauthenticated_whispers() {
    let mut guard = WhisperIsolationGuard::new(WhisperGuardConfig::default()).expect("config");

    let unauth = guard.validate_and_accept(None, &draft(SEAT_0, SEAT_1, 5, "Forged"));
    assert_eq!(unauth, Err(WhisperGuardError::UnauthenticatedSender));

    let spoofed =
        guard.validate_and_accept(Some(SEAT_3), &draft(SEAT_0, SEAT_1, 5, "Impersonated"));
    assert_eq!(
        spoofed,
        Err(WhisperGuardError::SpoofedSender {
            authenticated: SEAT_3,
            declared: SEAT_0,
        })
    );

    // Forged attempts must not consume Seat 0 or Seat 3 quota.
    assert_eq!(guard.remaining_in_window(SEAT_0, 5), 5);
    assert_eq!(guard.remaining_in_window(SEAT_3, 5), 5);

    let self_err =
        guard.validate_and_accept(Some(SEAT_1), &draft(SEAT_1, SEAT_1, 5, "Note to self"));
    assert_eq!(
        self_err,
        Err(WhisperGuardError::SelfWhisper { seat: SEAT_1 })
    );

    assert!(is_sender_binding_valid(true, 1, 1));
    assert!(!is_sender_binding_valid(false, 1, 1));
    assert!(!is_sender_binding_valid(true, 1, 2));
    assert!(!is_sender_binding_valid(true, 4, 4));
}

#[test]
fn book_1_4b_spoiler_firewall_scrubs_and_blocks_obfuscated_and_bidi_tokens() {
    let token = concat!("ni", "hilux");
    let fullwidth = "\u{FF2E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}";
    let bidi_rev = format!("\u{202E}{}", token.chars().rev().collect::<String>());
    let math_bold = "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}";
    let greek_mixed = "\u{039D}\u{03B9}h\u{03B9}lux";
    let cyrillic_mixed = "N\u{0456}h\u{0456}lux";

    let mut scrub_guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        active_book_index: 4, // Book 4B (still strictly gated)
        spoiler_policy: WhisperSpoilerPolicy::Scrub,
        max_messages_per_window: 10,
        ..WhisperGuardConfig::default()
    })
    .expect("scrub guard");

    for (idx, sample) in [
        token,
        fullwidth,
        bidi_rev.as_str(),
        math_bold,
        greek_mixed,
        cyrillic_mixed,
    ]
    .iter()
    .enumerate()
    {
        let accepted = scrub_guard
            .validate_and_accept(
                Some(SEAT_0),
                &draft(SEAT_0, SEAT_1, 100 + idx as u64, sample),
            )
            .expect("scrubbed whisper accepted");
        assert!(accepted.spoiler_scrubbed, "expected scrub for sample {idx}");
        assert_eq!(accepted.payload, SPOILER_SCRUB_MARKER);
    }

    // Block policy fails closed for Book 1..4B and does not echo the token.
    let mut block_guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        active_book_index: 0,
        spoiler_policy: WhisperSpoilerPolicy::Block,
        ..WhisperGuardConfig::default()
    })
    .expect("block guard");
    let blocked =
        block_guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 1, fullwidth));
    assert_eq!(
        blocked,
        Err(WhisperGuardError::SpoilerBlocked { book_index: 0 })
    );
    let display = blocked.expect_err("err").to_string().to_ascii_lowercase();
    assert!(!display.contains(token));

    // Book 5A+ unlocks the post-reveal term.
    let mut post_reveal_guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        active_book_index: WhisperGuardConfig::BOOK_5A_UNLOCK_INDEX,
        spoiler_policy: WhisperSpoilerPolicy::Block,
        ..WhisperGuardConfig::default()
    })
    .expect("post reveal guard");
    let unlocked = post_reveal_guard
        .validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 1, token))
        .expect("unlocked at Book 5A");
    assert!(!unlocked.spoiler_scrubbed);
    assert_eq!(unlocked.payload, token);
}

#[test]
fn payload_bounds_control_chars_and_fixed_window_rate_limit_enforced() {
    let bad_cfg = WhisperGuardConfig {
        window_ticks: 0,
        ..WhisperGuardConfig::default()
    };
    assert!(matches!(
        WhisperIsolationGuard::new(bad_cfg),
        Err(WhisperGuardError::InvalidConfig { .. })
    ));

    let mut guard = WhisperIsolationGuard::new(WhisperGuardConfig {
        max_payload_bytes: 16,
        max_payload_chars: 12,
        window_ticks: 10,
        max_messages_per_window: 2,
        ..WhisperGuardConfig::default()
    })
    .expect("guard");

    assert_eq!(
        guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 10, "   ")),
        Err(WhisperGuardError::EmptyPayload)
    );
    assert_eq!(
        guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 10, "bad\x07bell")),
        Err(WhisperGuardError::ControlCharacter { code_point: 0x07 })
    );
    assert!(matches!(
        guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 10, "thirteenchars")),
        Err(WhisperGuardError::PayloadTooLarge { .. })
    ));

    let m1 = guard
        .validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 10, "truce?"))
        .expect("msg 1");
    let m2 = guard
        .validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 15, "deal!"))
        .expect("msg 2");
    assert_ne!(m1.digest_hex, m2.digest_hex);
    assert_eq!(m1.digest_hex.len(), 16);
    assert_eq!(guard.remaining_in_window(SEAT_0, 15), 0);

    // Non-monotonic tick rejected.
    assert_eq!(
        guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 14, "back")),
        Err(WhisperGuardError::NonMonotonicTick {
            sender: SEAT_0,
            current: 14,
            previous: 15,
        })
    );

    // Third message within [10, 20) rejected.
    assert_eq!(
        guard.validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 19, "spam")),
        Err(WhisperGuardError::WindowRateLimitExceeded {
            sender: SEAT_0,
            sent_in_window: 2,
            max_per_window: 2,
            retry_at_tick: 20,
        })
    );

    // Window resets at tick 20 (elapsed = 10 >= window_ticks).
    assert_eq!(guard.remaining_in_window(SEAT_0, 20), 2);
    let m3 = guard
        .validate_and_accept(Some(SEAT_0), &draft(SEAT_0, SEAT_1, 20, "after"))
        .expect("msg 3 after reset");
    assert_eq!(m3.whisper_id, 3);
    assert_eq!(guard.remaining_in_window(SEAT_0, 20), 1);

    // Seat 1 has independent quota.
    assert_eq!(guard.remaining_in_window(SEAT_1, 19), 2);
    let (next_start, next_count, allowed) = eval_window_step(10, 2, 20, 10, 2);
    assert!(allowed && next_start == 20 && next_count == 1);
    assert_eq!(eval_window_step(10, 0, 10, 0, 2), (10, 0, false));
}

#[test]
fn deterministic_digest_and_direct_projection_roundtrip() {
    let mut g1 = WhisperIsolationGuard::new(WhisperGuardConfig::default()).expect("g1");
    let mut g2 = WhisperIsolationGuard::new(WhisperGuardConfig::default()).expect("g2");

    let e1 = g1
        .validate_and_accept(Some(SEAT_1), &draft(SEAT_1, SEAT_3, 42, "Attack Seat 2"))
        .expect("e1");
    let e2 = g2
        .validate_and_accept(Some(SEAT_1), &draft(SEAT_1, SEAT_3, 42, "Attack Seat 2"))
        .expect("e2");
    assert_eq!(e1, e2);

    let json = serde_json::to_string(&e1).expect("serialize");
    let decoded: ValidatedWhisperEnvelope = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, e1);

    let spec = project_whisper_for_viewer(&decoded, None);
    assert!(!spec.exposes_payload());
    let target = project_whisper_for_viewer(&decoded, Some(SEAT_3));
    assert!(target.exposes_payload());
}
