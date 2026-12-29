//! Integration QA tests for `ef-net-session-sync`.
//!
//! Covers session snapshot delta bounds, monotonic sequence enforcement,
//! stale/out-of-order/unredacted rejection, checkpoint interval rotation,
//! and deterministic payload/state checksums.
#![forbid(unsafe_code)]

use ef_commander_lobby::RoomPhase;
use ef_net_commander::BetrayalModeFlag;
use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp, MAX_DELTA_BYTES,
    MIN_DELTA_BYTES, RedactedDeltaOp, SESSION_SYNC_BOUNDS_KANI_HARNESS_COUNT, SeatZoneState,
    SessionPacketFlowState, SessionSyncBoundsError, SessionSyncEnvelope, SessionSyncReport,
    SyncEnvelopeKind, SyncError, advance_session_seq_pure, check_packet_flow_conservation_pure,
    checked_next_seq_pure, compute_authoritative_checksum, compute_payload_digest,
    redact_seats_for_viewer, run_net_session_sync_showcase, verify_redaction,
};

fn make_pod(count: usize) -> Vec<SeatZoneState> {
    (0..count)
        .map(|i| {
            let mut seat = SeatZoneState::new(i, format!("Seat_{i}"));
            seat.command_zone = vec![format!("Cmd_{i}")];
            seat.hand = vec![format!("Hand_{i}")];
            seat.library = vec![format!("Lib_{i}")];
            seat.exile_face_down = vec![format!("FD_{i}")];
            seat
        })
        .collect()
}

#[test]
fn session_flow_clamping_overflow_and_conservation_bounds() {
    assert_eq!(SESSION_SYNC_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Zero capacity clamps to 1.
    let mut flow = SessionPacketFlowState::new(0);
    assert_eq!(flow.max_in_flight(), 1);
    assert!(!flow.has_seq());
    assert_eq!(flow.last_seq(), 0);
    assert!(flow.is_conserved());

    assert_eq!(
        flow.drop_one(),
        Err(SessionSyncBoundsError::NothingToAckOrDrop)
    );

    // First sequence 0 is accepted when !has_seq, then rejected on replay.
    assert_eq!(advance_session_seq_pure(0, false, 0), (0, true));
    assert_eq!(advance_session_seq_pure(0, true, 0), (0, false));
    assert_eq!(flow.accept_next_seq(0, MIN_DELTA_BYTES), Ok(0));
    assert!(flow.has_seq());
    assert_eq!(
        flow.accept_next_seq(0, MIN_DELTA_BYTES),
        Err(SessionSyncBoundsError::StaleOrReplaySequence {
            last_seq: 0,
            received_seq: 0
        })
    );

    // Ack frees the 1-slot window; oversized delta fails without mutating state.
    flow.ack_one().expect("ack");
    assert_eq!(flow.in_flight(), 0);
    assert_eq!(flow.acked(), 1);
    assert_eq!(
        flow.accept_next_seq(1, MAX_DELTA_BYTES + 1),
        Err(SessionSyncBoundsError::DeltaPacketTooLarge {
            bytes: MAX_DELTA_BYTES + 1,
            max_bytes: MAX_DELTA_BYTES
        })
    );
    assert_eq!(flow.last_seq(), 0);
    assert_eq!(flow.sent(), 1);
    assert!(flow.is_conserved());

    // Overflow-free u128 conservation check at u64::MAX boundary.
    assert!(check_packet_flow_conservation_pure(
        u64::MAX,
        0,
        0,
        u64::MAX
    ));
    assert!(!check_packet_flow_conservation_pure(
        u64::MAX,
        1,
        0,
        u64::MAX
    ));
    assert_eq!(checked_next_seq_pure(u64::MAX), None);

    let json = serde_json::to_string(&flow).expect("serialize flow");
    let back: SessionPacketFlowState = serde_json::from_str(&json).expect("deserialize flow");
    assert_eq!(back, flow);

    for err in [
        SessionSyncBoundsError::StaleOrReplaySequence {
            last_seq: 5,
            received_seq: 4,
        },
        SessionSyncBoundsError::SequenceOverflow { last_seq: u64::MAX },
        SessionSyncBoundsError::DeltaPacketEmpty,
        SessionSyncBoundsError::DeltaPacketTooLarge {
            bytes: 70_000,
            max_bytes: MAX_DELTA_BYTES,
        },
        SessionSyncBoundsError::InFlightWindowFull {
            in_flight: 1,
            cap: 1,
        },
        SessionSyncBoundsError::NothingToAckOrDrop,
        SessionSyncBoundsError::CounterOverflow,
    ] {
        let msg = err.to_string();
        assert!(!msg.is_empty() && msg.is_ascii());
    }
}

#[test]
fn delta_checkpoint_interval_and_monotonic_envelope_sequence_hold() {
    let mut coord = AuthoritativeSyncCoordinator::new(
        "pod-interval-qa",
        make_pod(4),
        DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
        2,
    )
    .expect("coordinator");

    let initial_packets = coord.emit_full_checkpoint().expect("initial checkpoint");
    assert_eq!(initial_packets.len(), 4);
    assert_eq!(coord.checkpoints().len(), 1);

    let _ = coord
        .apply_delta(
            2,
            vec![
                DeltaOp::CastCommander {
                    seat: 0,
                    card: "Cmd_0".to_owned(),
                },
                DeltaOp::AdjustLife { seat: 1, delta: -2 },
            ],
        )
        .expect("delta 1");
    assert_eq!(coord.checkpoints().len(), 1);

    let _ = coord
        .apply_delta(
            3,
            vec![
                DeltaOp::ExileFaceUp {
                    seat: 2,
                    card: "Hand_2".to_owned(),
                },
                DeltaOp::AdvanceTurn {
                    active_seat: 1,
                    turn_number: 2,
                },
            ],
        )
        .expect("delta 2 triggers checkpoint");
    assert_eq!(coord.checkpoints().len(), 2);

    AuthoritativeSyncCoordinator::validate_monotonic_sequence(coord.emitted_envelopes())
        .expect("strictly monotonic");

    assert!(matches!(
        coord.disconnect_seat(9),
        Err(SyncError::UnknownSeat {
            seat: 9,
            seat_count: 4
        })
    ));
    assert!(matches!(
        coord.reconnect_seat(9),
        Err(SyncError::UnknownSeat {
            seat: 9,
            seat_count: 4
        })
    ));

    for (kind, expected_json) in [
        (SyncEnvelopeKind::FullCheckpoint, "\"full_checkpoint\""),
        (SyncEnvelopeKind::DeltaEvent, "\"delta_event\""),
        (SyncEnvelopeKind::ReconnectCatchUp, "\"reconnect_catch_up\""),
        (SyncEnvelopeKind::DesyncRecovery, "\"desync_recovery\""),
        (SyncEnvelopeKind::SpectatorDelayed, "\"spectator_delayed\""),
    ] {
        let encoded = serde_json::to_string(&kind).expect("serialize kind");
        assert_eq!(encoded, expected_json);
        let decoded: SyncEnvelopeKind = serde_json::from_str(&encoded).expect("deserialize kind");
        assert_eq!(decoded, kind);
    }
}

#[test]
fn stale_out_of_order_and_unredacted_envelopes_fail_closed() {
    let env = SessionSyncEnvelope {
        seq: 10,
        kind: SyncEnvelopeKind::DeltaEvent,
        recipient_seat: Some(1),
        state_checksum: 0xDEAD,
        hidden_zones_redacted: true,
        payload_digest: 0xBEEF,
        delta_ops_count: 1,
    };

    assert!(env.validate_against(None, 0xDEAD).is_ok());
    assert!(env.validate_against(Some(9), 0xDEAD).is_ok());
    assert!(matches!(
        env.validate_against(Some(10), 0xDEAD),
        Err(SyncError::SequenceRegression {
            expected_after: 10,
            got: 10
        })
    ));
    assert!(matches!(
        env.validate_against(Some(15), 0xDEAD),
        Err(SyncError::SequenceRegression {
            expected_after: 15,
            got: 10
        })
    ));
    assert!(matches!(
        env.validate_against(Some(9), 0xFACE),
        Err(SyncError::ChecksumMismatch {
            seat: Some(1),
            expected: 0xFACE,
            got: 0xDEAD
        })
    ));

    let mut coord = AuthoritativeSyncCoordinator::new(
        "pod-audit-qa",
        make_pod(4),
        DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
        4,
    )
    .expect("coordinator");
    let mut packets = coord.emit_full_checkpoint().expect("checkpoint");
    packets[0].envelope.hidden_zones_redacted = false;
    assert!(matches!(
        coord.audit_packet(&packets[0]),
        Err(SyncError::UnredactedHiddenZone { .. })
    ));
    assert_eq!(coord.redaction_leaks_blocked(), 1);

    // Unknown seat inside view slice is rejected.
    let seats = make_pod(4);
    let mut views = redact_seats_for_viewer(&seats, Some(0));
    views[0].seat_index = 99;
    assert!(matches!(
        verify_redaction(&seats, Some(0), &views, false),
        Err(SyncError::UnknownSeat {
            seat: 99,
            seat_count: 4
        })
    ));

    // Foreign card smuggled into owner's own_hand is rejected.
    let mut smuggled = redact_seats_for_viewer(&seats, Some(0));
    smuggled[0].own_hand = Some(vec!["Hand_1".to_owned()]);
    assert!(matches!(
        verify_redaction(&seats, Some(0), &smuggled, false),
        Err(SyncError::UnredactedHiddenZone {
            leaked_owner_seat: 1,
            ..
        })
    ));

    assert!(matches!(
        coord.poll_spectator("unregistered"),
        Err(SyncError::UnknownSpectator { .. })
    ));
}

#[test]
fn payload_digest_and_authoritative_checksum_are_deterministic_and_sensitive() {
    let seats = make_pod(4);
    let views = redact_seats_for_viewer(&seats, Some(0));
    let ops_a = vec![RedactedDeltaOp::AdjustLife { seat: 0, delta: -3 }];
    let ops_b = vec![RedactedDeltaOp::AdjustLife { seat: 0, delta: -4 }];

    let d1 = compute_payload_digest(&views, &ops_a);
    let d2 = compute_payload_digest(&views, &ops_a);
    let d3 = compute_payload_digest(&views, &ops_b);
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);

    let c_base = compute_authoritative_checksum(
        &seats,
        0,
        1,
        RoomPhase::InMatch,
        BetrayalModeFlag::PureCoOp,
    );
    let c_seat = compute_authoritative_checksum(
        &seats,
        1,
        1,
        RoomPhase::InMatch,
        BetrayalModeFlag::PureCoOp,
    );
    let c_turn = compute_authoritative_checksum(
        &seats,
        0,
        2,
        RoomPhase::InMatch,
        BetrayalModeFlag::PureCoOp,
    );
    assert_ne!(c_base, c_seat);
    assert_ne!(c_base, c_turn);

    let r1 = run_net_session_sync_showcase();
    let r2 = run_net_session_sync_showcase();
    assert_eq!(r1.report_digest, r2.report_digest);
    let json = serde_json::to_string_pretty(&r1).expect("serialize showcase");
    assert!(json.is_ascii());
    let decoded: SessionSyncReport = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, r1);
}
