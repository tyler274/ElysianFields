#![forbid(unsafe_code)]
//! Integration tests for cross-pod state isolation, seat-scoped visibility
//! redaction, 64-slot reconnect anti-replay cursors, and unanimous Ante gating.

use ef_commander_lobby::DecklistPrivacyMode;
use ef_multiplayer_pod_server::{
    AnteVote, POD_ISOLATION_KANI_HARNESS_COUNT, PodIsolationError, PodReplayCursor,
    PodScopedEnvelope, PodSeatBinding, PodSeatDeckSnapshot, RECONNECT_REPLAY_WINDOW_SIZE,
    ReplayCursorDecision, ct_eq_bytes, evaluate_four_seat_ante_consensus, redact_pod_seat_snapshot,
    validate_pod_command_scope, verify_unique_pod_registry,
};

#[test]
fn cross_pod_isolation_and_unique_registry_reject_foreign_and_forged_commands() {
    assert_eq!(POD_ISOLATION_KANI_HARNESS_COUNT, 2);
    assert!(verify_unique_pod_registry(&[101, 202, 303]).is_ok());
    assert_eq!(
        verify_unique_pod_registry(&[101, 0, 303]),
        Err(PodIsolationError::InvalidZeroPodId)
    );
    assert_eq!(
        verify_unique_pod_registry(&[101, 202, 101]),
        Err(PodIsolationError::DuplicatePodId { pod_id: 101 })
    );

    let tok0 = [0xAA; 32];
    let tok1 = [0xBB; 32];
    let bindings = [
        PodSeatBinding {
            pod_id: 101,
            seat_id: 0,
            expected_token: tok0,
        },
        PodSeatBinding {
            pod_id: 101,
            seat_id: 1,
            expected_token: tok1,
        },
    ];

    let good = PodScopedEnvelope {
        pod_id: 101,
        seat_id: 0,
        session_token: tok0,
        sequence: 1,
    };
    assert!(validate_pod_command_scope(101, &bindings, &good).is_ok());

    let foreign_pod = PodScopedEnvelope {
        pod_id: 202,
        ..good
    };
    assert_eq!(
        validate_pod_command_scope(101, &bindings, &foreign_pod),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 101,
            got_pod_id: 202,
        })
    );

    let bad_tok = PodScopedEnvelope {
        session_token: tok1,
        ..good
    };
    assert_eq!(
        validate_pod_command_scope(101, &bindings, &bad_tok),
        Err(PodIsolationError::InvalidSessionToken {
            pod_id: 101,
            seat_id: 0,
        })
    );

    assert!(ct_eq_bytes(&tok0, &tok0));
    assert!(!ct_eq_bytes(&tok0, &tok1));
    assert!(!ct_eq_bytes(&[1, 2], &[1, 2, 3]));
}

#[test]
fn seat_visibility_redaction_protects_closed_decklists_and_owner_zones() {
    let snap = PodSeatDeckSnapshot {
        pod_id: 42,
        seat_id: 0,
        commanders: vec![10],
        decklist_cards: vec![10, 20, 30],
        hand_cards: vec![40, 50],
        library_top: Some(60),
        deck_count: 98,
        hand_count: 7,
    };

    // Cross-pod inspection fails closed.
    assert!(
        redact_pod_seat_snapshot(
            &snap,
            99,
            Some(0),
            true,
            DecklistPrivacyMode::FullOpenDecklists
        )
        .is_err()
    );

    // Opponent under HostValidationOnly sees neither commanders nor decklist nor hand.
    let closed_opp = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(1),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("same pod");
    assert!(closed_opp.commanders.is_empty());
    assert!(closed_opp.decklist_cards.is_empty());
    assert!(closed_opp.hand_cards.is_empty());
    assert_eq!(closed_opp.library_top, None);
    assert!(closed_opp.redacted);

    // Opponent under RevealCommandersOnly sees commanders only.
    let cmd_opp = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(1),
        false,
        DecklistPrivacyMode::RevealCommandersOnly,
    )
    .expect("same pod");
    assert_eq!(cmd_opp.commanders, vec![10]);
    assert!(cmd_opp.decklist_cards.is_empty());
    assert!(cmd_opp.hand_cards.is_empty());

    // Even under FullOpenDecklists, hidden hand & library top stay owner-only.
    let open_opp = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(1),
        false,
        DecklistPrivacyMode::FullOpenDecklists,
    )
    .expect("same pod");
    assert_eq!(open_opp.decklist_cards, vec![10, 20, 30]);
    assert!(open_opp.hand_cards.is_empty());
    assert_eq!(open_opp.library_top, None);

    // Owner sees everything.
    let owner = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(0),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("same pod");
    assert_eq!(owner.hand_cards, vec![40, 50]);
    assert_eq!(owner.library_top, Some(60));
    assert!(!owner.redacted);
}

#[test]
fn replay_cursor_and_ante_consensus_enforce_strict_boundaries() {
    let mut cursor = PodReplayCursor::new();
    assert_eq!(cursor.accept_seq(0), ReplayCursorDecision::RejectZero);
    assert_eq!(
        cursor.accept_seq(RECONNECT_REPLAY_WINDOW_SIZE + 1),
        ReplayCursorDecision::RejectForwardJump {
            highest: 0,
            incoming: 65,
        }
    );
    assert_eq!(cursor.accept_seq(10), ReplayCursorDecision::Accept);
    assert_eq!(
        cursor.accept_seq(10),
        ReplayCursorDecision::RejectDuplicate { incoming: 10 }
    );
    assert_eq!(cursor.accept_seq(8), ReplayCursorDecision::Accept);
    assert_eq!(cursor.accept_seq(70), ReplayCursorDecision::Accept);
    assert_eq!(
        cursor.accept_seq(6),
        ReplayCursorDecision::RejectStale {
            highest: 70,
            incoming: 6,
        }
    );
    assert_eq!(
        cursor.accept_seq(135),
        ReplayCursorDecision::RejectForwardJump {
            highest: 70,
            incoming: 135,
        }
    );

    let all_in = evaluate_four_seat_ante_consensus(7, [AnteVote::OptIn; 4]);
    assert!(all_in.ante_enabled);
    assert!(all_in.starter_decks_protected);
    assert!(all_in.learned_designs_protected);
    assert_eq!(all_in.digest_hex.len(), 16);

    let missing = evaluate_four_seat_ante_consensus(
        7,
        [
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::Missing,
            AnteVote::OptIn,
        ],
    );
    assert!(!missing.ante_enabled);
    assert_eq!(missing.missing_count, 1);

    let declined = evaluate_four_seat_ante_consensus(
        7,
        [
            AnteVote::OptIn,
            AnteVote::Decline,
            AnteVote::OptIn,
            AnteVote::OptIn,
        ],
    );
    assert!(!declined.ante_enabled);
    assert_eq!(declined.decline_count, 1);
}
