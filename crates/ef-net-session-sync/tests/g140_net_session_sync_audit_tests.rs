//! Targeted regression tests for `ef_net_session_sync` audit hardening.

#![forbid(unsafe_code)]

use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DeltaOp, SeatZoneState, SessionPacketFlowState, SyncError,
};

fn make_seats(indices: &[usize]) -> Vec<SeatZoneState> {
    indices
        .iter()
        .map(|&i| {
            let mut s = SeatZoneState::new(i, format!("Seat {i}"));
            s.hand = vec![format!("SecretHand_{i}")];
            s.library = vec![format!("SecretLib_{i}")];
            s
        })
        .collect()
}

#[test]
fn rejects_duplicate_seat_indices_fail_closed() {
    let err = AuthoritativeSyncCoordinator::new("dup-room", make_seats(&[0, 0, 1, 2]), 30, 4)
        .expect_err("duplicate seat index must fail closed");
    assert!(matches!(
        err,
        SyncError::UnknownSeat {
            seat: 0,
            seat_count: 4
        }
    ));
}

#[test]
fn apply_delta_is_atomic_when_later_op_targets_unknown_seat() {
    let mut coord =
        AuthoritativeSyncCoordinator::new("atomic-room", make_seats(&[0, 1, 2, 3]), 30, 4)
            .expect("valid coordinator");
    let _ = coord.emit_full_checkpoint().expect("initial checkpoint");

    let tick_before = coord.current_tick();
    let checksum_before = coord.authoritative_checksum();
    let seq_before = coord.current_seq();

    let err = coord
        .apply_delta(
            7,
            vec![
                DeltaOp::AdjustLife {
                    seat: 0,
                    delta: -12,
                },
                DeltaOp::AdjustLife {
                    seat: 99,
                    delta: -5,
                },
            ],
        )
        .expect_err("unknown seat must fail atomically");

    assert!(matches!(
        err,
        SyncError::UnknownSeat {
            seat: 99,
            seat_count: 4
        }
    ));
    assert_eq!(coord.current_tick(), tick_before);
    assert_eq!(coord.authoritative_checksum(), checksum_before);
    assert_eq!(coord.current_seq(), seq_before);
}

#[test]
fn huge_spectator_delay_does_not_oom_and_packet_flow_stays_conserved() {
    let coord =
        AuthoritativeSyncCoordinator::new("delay-room", make_seats(&[0, 1, 2, 3]), u32::MAX, 4)
            .expect("extreme spectator delay must clamp initial buffer capacity");
    assert_eq!(coord.spectator_delay_ticks(), u32::MAX);

    let mut flow = SessionPacketFlowState::new(2);
    assert_eq!(flow.accept_next_seq(1, 64), Ok(1));
    assert_eq!(flow.accept_next_seq(2, 64), Ok(2));
    assert!(flow.accept_next_seq(3, 64).is_err()); // window full
    assert!(flow.accept_next_seq(2, 64).is_err()); // replay rejected
    assert!(flow.ack_one().is_ok());
    assert!(flow.drop_one().is_ok());
    assert!(flow.is_conserved());
}
