#![forbid(unsafe_code)]
//! G144.85 QA suite for `ef-net-session-sync`.
//!
//! Covers delta-size bounds, strict sequence monotonicity, packet-flow conservation,
//! and hidden-zone/delta redaction enforcement across seats and spectators.

use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DeltaOp, MAX_DELTA_BYTES, RedactedDeltaOp, SeatZoneState,
    SessionPacketFlowState, SessionSyncBoundsError, SyncError, verify_delta_redaction,
    verify_redaction,
};

fn build_seats() -> Vec<SeatZoneState> {
    (0..4)
        .map(|i| {
            let mut s = SeatZoneState::new(i, format!("Pilot {i}"));
            s.hand = vec![format!("HAND_SECRET_{i}")];
            s.library = vec![format!("LIB_SECRET_{i}")];
            s.exile_face_down = vec![format!("EXILE_FD_SECRET_{i}")];
            s
        })
        .collect()
}

#[test]
fn session_packet_flow_enforces_delta_bounds_monotonic_seq_and_conservation() {
    let mut flow = SessionPacketFlowState::new(2);
    assert_eq!(
        flow.accept_next_seq(1, 0),
        Err(SessionSyncBoundsError::DeltaPacketEmpty)
    );
    assert_eq!(
        flow.accept_next_seq(1, MAX_DELTA_BYTES + 1),
        Err(SessionSyncBoundsError::DeltaPacketTooLarge {
            bytes: MAX_DELTA_BYTES + 1,
            max_bytes: MAX_DELTA_BYTES,
        })
    );
    assert_eq!(flow.accept_next_seq(10, 128), Ok(10));
    assert_eq!(
        flow.accept_next_seq(10, 128),
        Err(SessionSyncBoundsError::StaleOrReplaySequence {
            last_seq: 10,
            received_seq: 10,
        })
    );
    assert_eq!(flow.accept_next_seq(11, MAX_DELTA_BYTES), Ok(11));
    assert!(matches!(
        flow.accept_next_seq(12, 32),
        Err(SessionSyncBoundsError::InFlightWindowFull { .. })
    ));
    assert!(flow.ack_one().is_ok());
    assert!(flow.drop_one().is_ok());
    assert!(matches!(
        flow.ack_one(),
        Err(SessionSyncBoundsError::NothingToAckOrDrop)
    ));
    assert!(flow.is_conserved());
}

#[test]
fn redaction_and_delta_audits_block_opponent_and_spectator_leaks() {
    let seats = build_seats();
    let mut coord = AuthoritativeSyncCoordinator::new("g144-sync", seats.clone(), 20, 4)
        .expect("coordinator init");
    let packets = coord.emit_full_checkpoint().expect("checkpoint");
    for pkt in &packets {
        assert!(coord.audit_packet(pkt).is_ok());
        assert!(verify_redaction(&seats, pkt.envelope.recipient_seat, &pkt.views, false).is_ok());
    }

    let leaked_draw = vec![RedactedDeltaOp::DrawCard {
        seat: 0,
        card: Some("LIB_SECRET_0".to_owned()),
    }];
    assert!(matches!(
        verify_delta_redaction(Some(1), &leaked_draw),
        Err(SyncError::UnredactedHiddenZone { .. })
    ));
    assert!(matches!(
        verify_delta_redaction(None, &leaked_draw),
        Err(SyncError::UnredactedHiddenZone { .. })
    ));

    let leaked_fd = vec![RedactedDeltaOp::ExileFaceDown {
        seat: 0,
        card: Some("EXILE_FD_SECRET_0".to_owned()),
    }];
    assert!(matches!(
        verify_delta_redaction(Some(0), &leaked_fd),
        Err(SyncError::UnredactedHiddenZone { .. })
    ));

    let deltas = coord
        .apply_delta(
            5,
            vec![DeltaOp::ExileFaceDown {
                seat: 0,
                card: "LIB_SECRET_0".to_owned(),
            }],
        )
        .expect("exile face down delta");
    for pkt in deltas {
        assert!(!pkt.exposes_card_name("LIB_SECRET_0"));
        assert!(coord.audit_packet(&pkt).is_ok());
    }
}
