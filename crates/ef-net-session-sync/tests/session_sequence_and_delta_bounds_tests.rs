use ef_net_session_sync::{
    MAX_DELTA_BYTES, MAX_IN_FLIGHT_PACKETS, SessionPacketFlowState, SessionSyncBoundsError,
    checked_next_seq_pure, clamp_delta_bytes_pure, validate_delta_bytes_pure,
};

#[test]
fn sequence_monotonicity_replay_rejection_and_overflow() {
    assert_eq!(checked_next_seq_pure(0), Some(1));
    assert_eq!(checked_next_seq_pure(u64::MAX), None);

    let mut flow = SessionPacketFlowState::new(2);
    assert_eq!(flow.accept_next_seq(10, 128), Ok(10));
    assert_eq!(
        flow.accept_next_seq(10, 128),
        Err(SessionSyncBoundsError::StaleOrReplaySequence {
            last_seq: 10,
            received_seq: 10,
        })
    );
    assert_eq!(
        flow.accept_next_seq(9, 128),
        Err(SessionSyncBoundsError::StaleOrReplaySequence {
            last_seq: 10,
            received_seq: 9,
        })
    );
    assert_eq!(flow.accept_next_seq(11, 256), Ok(11));
    assert_eq!(
        flow.accept_next_seq(12, 64),
        Err(SessionSyncBoundsError::InFlightWindowFull {
            in_flight: 2,
            cap: 2,
        })
    );
    assert!(flow.is_conserved());
}

#[test]
fn delta_byte_caps_and_acked_in_flight_dropped_conservation() {
    assert_eq!(clamp_delta_bytes_pure(u32::MAX), MAX_DELTA_BYTES);
    assert!(!validate_delta_bytes_pure(0));
    assert!(validate_delta_bytes_pure(MAX_DELTA_BYTES));
    assert!(!validate_delta_bytes_pure(MAX_DELTA_BYTES + 1));

    let mut flow = SessionPacketFlowState::new(u32::MAX);
    assert_eq!(flow.max_in_flight(), MAX_IN_FLIGHT_PACKETS);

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
    assert_eq!(
        flow.ack_one(),
        Err(SessionSyncBoundsError::NothingToAckOrDrop)
    );

    flow.accept_next_seq(1, 100).expect("seq 1");
    flow.accept_next_seq(2, 200).expect("seq 2");
    flow.accept_next_seq(3, 300).expect("seq 3");
    flow.ack_one().expect("ack 1");
    flow.drop_one().expect("drop 1");
    assert_eq!(flow.sent(), 3);
    assert_eq!(flow.acked(), 1);
    assert_eq!(flow.dropped(), 1);
    assert_eq!(flow.in_flight(), 1);
    assert!(flow.is_conserved());
}
