#![forbid(unsafe_code)]
//! G142.27 QA integration tests for `ef-table-chat-whispers`.
//!
//! Covers `WhisperIsolationGuard` anti-spoof sender binding, self-whisper
//! rejection, control/empty/oversized payload bounds, fixed-window rate limits,
//! Book 1-4B spoiler scrubbing vs blocking, strict third-party redaction, and
//! deterministic replay digest checks.

use ef_table_chat_whispers::{
    SEAT_0, SEAT_1, SEAT_2, SEAT_3, WhisperEnvelopeDraft, WhisperGuardConfig, WhisperGuardError,
    WhisperIsolationGuard, WhisperSpoilerPolicy, eval_window_step, is_sender_binding_valid,
    is_whisper_recipient_authorized, project_whisper_for_viewer,
};

#[test]
fn whisper_guard_blocks_spoof_unauth_self_control_and_oversize_without_draining_quota() {
    assert!(!is_sender_binding_valid(false, 0, 0));
    assert!(!is_sender_binding_valid(true, 0, 1));
    assert!(!is_sender_binding_valid(true, 4, 4));
    assert!(is_sender_binding_valid(true, 2, 2));

    let cfg = WhisperGuardConfig {
        active_book_index: 0,
        spoiler_policy: WhisperSpoilerPolicy::Block,
        max_payload_bytes: 32,
        max_payload_chars: 20,
        window_ticks: 10,
        max_messages_per_window: 2,
    };
    let mut guard = WhisperIsolationGuard::new(cfg).expect("valid config");

    // Unauthenticated, spoofed, self, control-char, blank, and oversized drafts all fail closed.
    let base_draft = WhisperEnvelopeDraft {
        sender_seat: SEAT_0,
        recipient_seat: SEAT_1,
        tick: 1,
        payload: "deal?".to_owned(),
    };
    assert_eq!(
        guard.validate_and_accept(None, &base_draft),
        Err(WhisperGuardError::UnauthenticatedSender)
    );
    assert_eq!(
        guard.validate_and_accept(Some(SEAT_2), &base_draft),
        Err(WhisperGuardError::SpoofedSender {
            authenticated: SEAT_2,
            declared: SEAT_0,
        })
    );
    assert!(matches!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                recipient_seat: SEAT_0,
                ..base_draft.clone()
            },
        ),
        Err(WhisperGuardError::SelfWhisper { seat: SEAT_0 })
    ));
    assert!(matches!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                payload: "bad\nline".to_owned(),
                ..base_draft.clone()
            },
        ),
        Err(WhisperGuardError::ControlCharacter { .. })
    ));
    assert_eq!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                payload: "   ".to_owned(),
                ..base_draft.clone()
            },
        ),
        Err(WhisperGuardError::EmptyPayload)
    );
    assert!(matches!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                payload: "a".repeat(21),
                ..base_draft.clone()
            },
        ),
        Err(WhisperGuardError::PayloadTooLarge { .. })
    ));

    // Spoiler Block mode rejects gated v4.x token without echoing it.
    let gated = concat!("nihi", "lux");
    assert_eq!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                payload: format!("ask {gated}"),
                ..base_draft.clone()
            },
        ),
        Err(WhisperGuardError::SpoilerBlocked { book_index: 0 })
    );

    // Rejected submissions did not consume SEAT_0's 2-message quota.
    let e1 = guard
        .validate_and_accept(Some(SEAT_0), &base_draft)
        .expect("first valid whisper");
    let e2 = guard
        .validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                tick: 2,
                payload: "ok deal".to_owned(),
                ..base_draft.clone()
            },
        )
        .expect("second valid whisper");
    assert!(matches!(
        guard.validate_and_accept(
            Some(SEAT_0),
            &WhisperEnvelopeDraft {
                tick: 3,
                payload: "third".to_owned(),
                ..base_draft
            },
        ),
        Err(WhisperGuardError::WindowRateLimitExceeded {
            retry_at_tick: 11,
            ..
        })
    ));
    assert_ne!(e1.digest_hex, e2.digest_hex);
}

#[test]
fn whisper_projection_isolation_scrubbing_and_window_step_bounds() {
    assert!(!is_whisper_recipient_authorized(0, 1, false, 0));
    assert!(!is_whisper_recipient_authorized(0, 1, true, 2));
    assert!(is_whisper_recipient_authorized(0, 1, true, 0));
    assert!(is_whisper_recipient_authorized(0, 1, true, 1));

    // Fixed-window transition helper fails closed on zero window or zero cap.
    assert_eq!(eval_window_step(0, 0, 5, 0, 3), (0, 0, false));
    assert_eq!(eval_window_step(0, 0, 5, 10, 0), (0, 0, false));
    assert_eq!(eval_window_step(0, 3, 5, 10, 3), (0, 3, false));
    assert_eq!(eval_window_step(0, 3, 10, 10, 3), (10, 1, true));

    let gated = concat!("ni", "hilux");
    let run = || {
        let mut guard = WhisperIsolationGuard::new(WhisperGuardConfig::default()).expect("default");
        let env = guard
            .validate_and_accept(
                Some(SEAT_0),
                &WhisperEnvelopeDraft {
                    sender_seat: SEAT_0,
                    recipient_seat: SEAT_1,
                    tick: 5,
                    payload: format!("secret {gated} tip"),
                },
            )
            .expect("scrubbed whisper accepted");
        assert!(env.spoiler_scrubbed);
        assert!(!env.payload.to_ascii_lowercase().contains(gated));

        // Bystanders and spectators receive zero text and zero endpoint metadata.
        for unauthorized in [Some(SEAT_2), Some(SEAT_3), None] {
            let proj = project_whisper_for_viewer(&env, unauthorized);
            assert!(!proj.visible);
            assert_eq!(proj.sender_seat, None);
            assert_eq!(proj.recipient_seat, None);
            assert_eq!(proj.payload, None);
            assert!(!proj.spoiler_scrubbed);
        }
        assert!(project_whisper_for_viewer(&env, Some(SEAT_0)).visible);
        assert!(project_whisper_for_viewer(&env, Some(SEAT_1)).visible);
        env.digest_hex
    };
    assert_eq!(run(), run());
}
