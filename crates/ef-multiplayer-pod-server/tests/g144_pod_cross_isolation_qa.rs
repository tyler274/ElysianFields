#![forbid(unsafe_code)]

//! G144 QA suite verifying cross-pod command/snapshot isolation, constant-time
//! token comparison, 64-slot anti-replay cursor invariants, and unanimous 4-seat
//! Ante consensus in `ef-multiplayer-pod-server`.

use ef_commander_lobby::DecklistPrivacyMode;
use ef_multiplayer_pod_server::{
    AnteVote, PodIsolationError, PodReplayCursor, PodScopedEnvelope, PodSeatBinding,
    PodSeatDeckSnapshot, ReplayCursorDecision, ct_eq_bytes, evaluate_four_seat_ante_consensus,
    redact_pod_seat_snapshot, validate_pod_command_scope, verify_unique_pod_registry,
};

#[test]
fn cross_pod_commands_and_hidden_zone_projections_fail_closed() {
    assert_eq!(
        verify_unique_pod_registry(&[0, 1]),
        Err(PodIsolationError::InvalidZeroPodId)
    );
    assert_eq!(
        verify_unique_pod_registry(&[7, 7]),
        Err(PodIsolationError::DuplicatePodId { pod_id: 7 })
    );
    assert!(verify_unique_pod_registry(&[7, 8, 9]).is_ok());

    let tok_a = [0xAA; 32];
    let tok_b = [0xBB; 32];
    assert!(ct_eq_bytes(&tok_a, &tok_a));
    assert!(!ct_eq_bytes(&tok_a, &tok_b));
    assert!(!ct_eq_bytes(&tok_a[..16], &tok_a));

    let bindings = [PodSeatBinding {
        pod_id: 7,
        seat_id: 0,
        expected_token: tok_a,
    }];
    assert_eq!(
        validate_pod_command_scope(
            7,
            &bindings,
            &PodScopedEnvelope {
                pod_id: 8,
                seat_id: 0,
                session_token: tok_a,
                sequence: 1,
            }
        ),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 7,
            got_pod_id: 8
        })
    );
    assert_eq!(
        validate_pod_command_scope(
            7,
            &bindings,
            &PodScopedEnvelope {
                pod_id: 7,
                seat_id: 0,
                session_token: tok_b,
                sequence: 1,
            }
        ),
        Err(PodIsolationError::InvalidSessionToken {
            pod_id: 7,
            seat_id: 0
        })
    );
    assert!(
        validate_pod_command_scope(
            7,
            &bindings,
            &PodScopedEnvelope {
                pod_id: 7,
                seat_id: 0,
                session_token: tok_a,
                sequence: 1,
            }
        )
        .is_ok()
    );

    let snap = PodSeatDeckSnapshot {
        pod_id: 7,
        seat_id: 0,
        commanders: vec![10],
        decklist_cards: vec![10, 11, 12],
        hand_cards: vec![11],
        library_top: Some(12),
        deck_count: 99,
        hand_count: 7,
    };
    assert_eq!(
        redact_pod_seat_snapshot(
            &snap,
            99,
            Some(0),
            true,
            DecklistPrivacyMode::FullOpenDecklists
        ),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 7,
            got_pod_id: 99
        })
    );

    let opp_open = redact_pod_seat_snapshot(
        &snap,
        7,
        Some(1),
        false,
        DecklistPrivacyMode::FullOpenDecklists,
    )
    .expect("same pod ok");
    assert!(opp_open.hand_cards.is_empty());
    assert_eq!(opp_open.library_top, None);

    let opp_closed = redact_pod_seat_snapshot(
        &snap,
        7,
        Some(1),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("same pod ok");
    assert!(opp_closed.decklist_cards.is_empty());
    assert!(opp_closed.hand_cards.is_empty());
    assert_eq!(opp_closed.library_top, None);
}

#[test]
fn replay_cursor_window_and_unanimous_ante_consensus_hold() {
    let mut cursor = PodReplayCursor::new();
    assert_eq!(cursor.accept_seq(0), ReplayCursorDecision::RejectZero);
    assert_eq!(cursor.accept_seq(1), ReplayCursorDecision::Accept);
    assert!(matches!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectDuplicate { incoming: 1 }
    ));
    assert!(matches!(
        cursor.accept_seq(66),
        ReplayCursorDecision::RejectForwardJump { .. }
    ));
    assert_eq!(cursor.accept_seq(65), ReplayCursorDecision::Accept);
    assert!(matches!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectStale { .. }
    ));

    let non_unanimous = evaluate_four_seat_ante_consensus(
        42,
        [
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::Decline,
        ],
    );
    assert!(!non_unanimous.ante_enabled);
    assert!(non_unanimous.starter_decks_protected);
    assert!(non_unanimous.learned_designs_protected);

    let unanimous_a = evaluate_four_seat_ante_consensus(
        42,
        [
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
        ],
    );
    let unanimous_b = evaluate_four_seat_ante_consensus(
        42,
        [
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
        ],
    );
    assert!(unanimous_a.ante_enabled);
    assert_eq!(unanimous_a.digest_hex, unanimous_b.digest_hex);
}
