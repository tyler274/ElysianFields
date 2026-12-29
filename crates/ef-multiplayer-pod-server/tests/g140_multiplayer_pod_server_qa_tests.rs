//! Integration QA tests for `ef-multiplayer-pod-server`.
//!
//! Covers room lifecycle and Rule-0 gating, host-validator and decklist
//! visibility redaction, exact reconnect anti-replay window bounds and token
//! checks, clock validation, and deterministic showcase/digest contracts.
#![forbid(unsafe_code)]

use ef_commander_lobby::{DecklistPrivacyMode, RoomPhase};
use ef_multiplayer_pod_server::{
    AnteVote, ClockConfig, ClockEvent, DEFAULT_POD_SEED, MAX_POD_SEATS, MIN_POD_SEATS,
    MultiplayerPodServerReport, POD_ISOLATION_KANI_HARNESS_COUNT, PodClock, PodConfig,
    PodDirectoryHost, PodIsolationError, PodReplayCursor, PodScopedEnvelope, PodSeatBinding,
    PodSeatDeckSnapshot, PodServerError, RECONNECT_REPLAY_WINDOW_SIZE, RESUME_TOKEN_HEX_LEN,
    ReconnectRequest, ReplayCursorDecision, derive_pod_resume_token,
    evaluate_four_seat_ante_consensus, evaluate_replay_cursor, redact_pod_seat_snapshot,
    run_multiplayer_pod_server_showcase, run_multiplayer_pod_server_showcase_json,
    validate_pod_command_scope,
};
use ef_net_session_sync::SeatZoneState;

fn make_zones(seat: usize) -> SeatZoneState {
    let mut z = SeatZoneState::new(seat, format!("Player_{seat}"));
    z.command_zone = vec![format!("Cmd_{seat}")];
    z.hand = vec![format!("Hand_{seat}")];
    z.library = vec![format!("Lib_{seat}")];
    z
}

#[test]
fn room_lifecycle_capacity_bounds_and_rule0_gating_hold() {
    assert!(matches!(
        PodConfig::new("too-small", MIN_POD_SEATS - 1),
        Err(PodServerError::InvalidSeatCount { count: 3, .. })
    ));
    assert!(matches!(
        PodConfig::new("too-large", MAX_POD_SEATS + 1),
        Err(PodServerError::InvalidSeatCount { count: 7, .. })
    ));

    let mut host = PodDirectoryHost::new("host-qa-01");
    for seats in MIN_POD_SEATS..=MAX_POD_SEATS {
        let pod_id = format!("pod-{seats}p");
        let cfg = PodConfig::new(&pod_id, seats).expect("valid capacity");
        let _ = host.create_pod(cfg).expect("create pod");
    }
    assert_eq!(host.pod_count(), 3);

    let dup_cfg = PodConfig::new("pod-4p", 4).expect("valid cfg");
    assert!(matches!(
        host.create_pod(dup_cfg),
        Err(PodServerError::DuplicatePodId { .. })
    ));
    assert!(matches!(
        host.pod("missing-pod"),
        Err(PodServerError::PodNotFound { .. })
    ));

    let pod = host.pod_mut("pod-4p").expect("pod-4p exists");
    for seat in 0..4 {
        let _ = pod
            .join_seat(
                seat,
                format!("Seat_{seat}"),
                format!("Deck_{seat}"),
                format!("Cmd_{seat}"),
                make_zones(seat),
            )
            .expect("join seat");
    }
    assert!(matches!(
        pod.join_seat(0, "Dup", "D", "C", make_zones(0)),
        Err(PodServerError::SeatAlreadyOccupied { seat: 0 })
    ));
    assert!(matches!(
        pod.join_seat(4, "Oob", "D", "C", make_zones(4)),
        Err(PodServerError::SeatOutOfRange {
            seat: 4,
            capacity: 4
        })
    ));

    // Cannot lock Rule-0 or start match without unanimous Rule-0 votes.
    assert!(matches!(
        pod.lock_rule0(),
        Err(PodServerError::Rule0ConsensusRequired { .. })
    ));
    assert!(matches!(
        pod.start_match(),
        Err(PodServerError::InvalidPhase { .. })
    ));

    for seat in 0..4 {
        pod.vote_rule0(seat, true).expect("vote yes");
    }
    pod.lock_rule0().expect("lock rule0");
    assert!(matches!(
        pod.vote_rule0(0, false),
        Err(PodServerError::Rule0Locked { .. })
    ));

    // Cannot start until all seats are ready.
    for seat in 0..3 {
        pod.set_ready(seat, true).expect("ready");
    }
    assert!(matches!(
        pod.start_match(),
        Err(PodServerError::NotAllSeatsReady { .. })
    ));
    pod.set_ready(3, true).expect("last seat ready");
    pod.start_match().expect("start match");
    assert_eq!(pod.summary().phase, RoomPhase::InMatch);
}

#[test]
fn host_validator_and_decklist_visibility_matrix_redacts_hidden_zones() {
    let snap = PodSeatDeckSnapshot {
        pod_id: 77,
        seat_id: 2,
        commanders: vec![101],
        decklist_cards: vec![101, 102, 103],
        hand_cards: vec![201, 202],
        library_top: Some(301),
        deck_count: 99,
        hand_count: 7,
    };

    for privacy in [
        DecklistPrivacyMode::HostValidationOnly,
        DecklistPrivacyMode::RevealCommandersOnly,
        DecklistPrivacyMode::FullOpenDecklists,
    ] {
        // Host validator sees commanders and full decklist for validation, never hand or library top.
        let host_view =
            redact_pod_seat_snapshot(&snap, 77, None, true, privacy).expect("host view");
        assert_eq!(host_view.commanders, vec![101]);
        assert_eq!(host_view.decklist_cards, vec![101, 102, 103]);
        assert!(host_view.hand_cards.is_empty());
        assert_eq!(host_view.library_top, None);
        assert!(host_view.redacted);

        // Public spectator sees strictly what privacy allows and never hand/library top.
        let spec_view =
            redact_pod_seat_snapshot(&snap, 77, None, false, privacy).expect("spectator view");
        assert!(spec_view.hand_cards.is_empty());
        assert_eq!(spec_view.library_top, None);
        assert!(spec_view.redacted);
        match privacy {
            DecklistPrivacyMode::HostValidationOnly => {
                assert!(spec_view.commanders.is_empty());
                assert!(spec_view.decklist_cards.is_empty());
            }
            DecklistPrivacyMode::RevealCommandersOnly => {
                assert_eq!(spec_view.commanders, vec![101]);
                assert!(spec_view.decklist_cards.is_empty());
            }
            DecklistPrivacyMode::FullOpenDecklists => {
                assert_eq!(spec_view.commanders, vec![101]);
                assert_eq!(spec_view.decklist_cards, vec![101, 102, 103]);
            }
        }
    }

    // Scope validator rejects zero pod_id, duplicate seat binding, foreign binding, and unknown seat.
    let tok = [0x11; 32];
    let env = PodScopedEnvelope {
        pod_id: 77,
        seat_id: 0,
        session_token: tok,
        sequence: 1,
    };
    let good_binding = PodSeatBinding {
        pod_id: 77,
        seat_id: 0,
        expected_token: tok,
    };
    assert_eq!(
        validate_pod_command_scope(0, &[good_binding], &env),
        Err(PodIsolationError::InvalidZeroPodId)
    );
    assert_eq!(
        validate_pod_command_scope(77, &[good_binding, good_binding], &env),
        Err(PodIsolationError::DuplicateSeatId {
            pod_id: 77,
            seat_id: 0
        })
    );
    let foreign_binding = PodSeatBinding {
        pod_id: 88,
        seat_id: 1,
        expected_token: tok,
    };
    assert_eq!(
        validate_pod_command_scope(77, &[good_binding, foreign_binding], &env),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 77,
            got_pod_id: 88
        })
    );
    assert_eq!(
        validate_pod_command_scope(
            77,
            &[good_binding],
            &PodScopedEnvelope { seat_id: 3, ..env }
        ),
        Err(PodIsolationError::UnknownSeat {
            pod_id: 77,
            seat_id: 3
        })
    );
}

#[test]
fn reconnect_cursor_exact_window_edges_and_pod_resume_token_bounds() {
    assert_eq!(POD_ISOLATION_KANI_HARNESS_COUNT, 2);

    // Exact forward-jump boundary at RECONNECT_REPLAY_WINDOW_SIZE (64).
    let (dec_edge, hi_edge, _) = evaluate_replay_cursor(10, 1, 10 + RECONNECT_REPLAY_WINDOW_SIZE);
    assert_eq!(dec_edge, ReplayCursorDecision::Accept);
    assert_eq!(hi_edge, 74);
    let (dec_over, _, _) = evaluate_replay_cursor(10, 1, 10 + RECONNECT_REPLAY_WINDOW_SIZE + 1);
    assert_eq!(
        dec_over,
        ReplayCursorDecision::RejectForwardJump {
            highest: 10,
            incoming: 75
        }
    );

    // Exact stale boundary: age 63 accepted, age 64 rejected.
    let mut cursor = PodReplayCursor::new();
    assert_eq!(cursor.accept_seq(64), ReplayCursorDecision::Accept);
    assert_eq!(cursor.accept_seq(1), ReplayCursorDecision::Accept);
    assert_eq!(cursor.accept_seq(65), ReplayCursorDecision::Accept);
    assert_eq!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectStale {
            highest: 65,
            incoming: 1
        }
    );

    // Pod resume token derivation is deterministic and fixed length.
    let t1 = derive_pod_resume_token("pod-qa", 1, DEFAULT_POD_SEED);
    let t2 = derive_pod_resume_token("pod-qa", 1, DEFAULT_POD_SEED);
    let t3 = derive_pod_resume_token("pod-qa", 2, DEFAULT_POD_SEED);
    assert_eq!(t1, t2);
    assert_ne!(t1, t3);
    assert_eq!(t1.len(), RESUME_TOKEN_HEX_LEN);
    assert!(t1.bytes().all(|b| b.is_ascii_hexdigit()));

    // PodMismatch and SequenceAhead fail closed during reconnect.
    let mut host = PodDirectoryHost::new("host-rc");
    let pod = host
        .create_pod(PodConfig::new("pod-rc", 4).expect("cfg"))
        .expect("pod");
    let mut tok1 = String::new();
    for seat in 0..4 {
        let tok = pod
            .join_seat(
                seat,
                format!("P{seat}"),
                format!("D{seat}"),
                format!("C{seat}"),
                make_zones(seat),
            )
            .expect("join");
        if seat == 1 {
            tok1 = tok;
        }
        pod.vote_rule0(seat, true).expect("vote");
    }
    pod.lock_rule0().expect("lock");
    for seat in 0..4 {
        pod.set_ready(seat, true).expect("ready");
    }
    pod.start_match().expect("start");
    let dseq = pod.disconnect_seat(1).expect("disconnect");

    assert!(matches!(
        pod.reconnect_seat(&ReconnectRequest {
            pod_id: "wrong-pod".to_owned(),
            seat_index: 1,
            last_seen_seq: dseq,
            resume_token: tok1.clone(),
        }),
        Err(PodServerError::PodMismatch { .. })
    ));
    assert!(matches!(
        pod.reconnect_seat(&ReconnectRequest {
            pod_id: "pod-rc".to_owned(),
            seat_index: 1,
            last_seen_seq: dseq.saturating_add(10),
            resume_token: tok1,
        }),
        Err(PodServerError::SequenceAhead { seat: 1, .. })
    ));
}

#[test]
fn clock_validation_extension_and_showcase_digest_determinism() {
    let base = ClockConfig::default();
    assert!(base.validate().is_ok());

    for invalid in [
        ClockConfig {
            chess_reserve_ms: 0,
            ..base
        },
        ClockConfig {
            turn_priority_ms: 0,
            ..base
        },
        ClockConfig {
            extension_bonus_ms: 0,
            ..base
        },
        ClockConfig {
            warning_threshold_ms: base.turn_priority_ms + 1,
            ..base
        },
    ] {
        assert!(matches!(
            invalid.validate(),
            Err(PodServerError::InvalidClockConfig(_))
        ));
    }

    assert!(matches!(
        PodClock::new(&[], base),
        Err(PodServerError::InvalidClockConfig(_))
    ));

    let mut clock = PodClock::new(
        &[0, 1],
        ClockConfig {
            chess_reserve_ms: 60_000,
            turn_priority_ms: 10_000,
            warning_threshold_ms: 4_000,
            increment_ms: 1_000,
            extension_bonus_ms: 5_000,
            initial_extensions: 0,
            max_timeout_strikes: 2,
        },
    )
    .expect("clock");
    clock.grant_extension(0).expect("grant extension");
    let ev = clock.tick(0, 10_000).expect("tick");
    assert_eq!(
        ev,
        ClockEvent::ExtensionConsumed {
            seat: 0,
            remaining_extensions: 0,
            refilled_turn_ms: 5_000,
        }
    );
    clock.on_action_completed(0).expect("complete action");
    let s0 = clock.seat_state(0).expect("seat 0");
    assert_eq!(s0.chess_remaining_ms, 51_000);
    assert_eq!(s0.turn_remaining_ms, 10_000);
    assert!(!s0.burning);

    let r1 = run_multiplayer_pod_server_showcase();
    let r2 = run_multiplayer_pod_server_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.directory_audit_digest, r2.directory_audit_digest);
    assert!(r1.reconnect.catchup_verified);
    assert!(r1.reconnect.grace_expiry_verified);
    assert!(r1.reconnect.malformed_token_rejected);
    assert!(r1.timeouts.auto_pass_verified);
    assert!(r1.timeouts.elimination_verified);
    assert!(r1.timeouts.pause_verified);
    assert!(r1.security.zero_hidden_info_leaks);
    assert!(r1.security.spectator_redaction_verified);
    assert!(r1.security.politics_and_duel_bridged);

    let json = run_multiplayer_pod_server_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    let decoded: MultiplayerPodServerReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(decoded, r1);

    let ante1 = evaluate_four_seat_ante_consensus(5, [AnteVote::OptIn; 4]);
    let ante2 = evaluate_four_seat_ante_consensus(5, [AnteVote::OptIn; 4]);
    assert_eq!(ante1.digest_hex, ante2.digest_hex);
}
