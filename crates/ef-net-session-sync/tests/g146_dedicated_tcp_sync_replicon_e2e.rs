#![forbid(unsafe_code)]
//! G146.34 end-to-end QA suite for `ef-net-session-sync`:
//! - Rejects empty/control/invisible/bidi `room_id` and `display_name`
//! - Verifies deterministic checkpoint parity and hidden-zone redaction across 4 seats

use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, SeatZoneState, SyncError, verify_redaction,
};

fn seats() -> Vec<SeatZoneState> {
    (0..4)
        .map(|i| {
            let mut s = SeatZoneState::new(i, format!("SyncPilot{i}"));
            s.hand = vec![format!("HAND_S{i}")];
            s.library = vec![format!("LIB_S{i}")];
            s.exile_face_down = vec![format!("FD_S{i}")];
            s
        })
        .collect()
}

#[test]
fn coordinator_rejects_control_bidi_identifiers_and_preserves_sync_parity() {
    for bad in ["", "   ", "room\0x", "room\u{202E}x", "room\u{200B}"] {
        assert!(matches!(
            AuthoritativeSyncCoordinator::new(bad, seats(), 10, 4),
            Err(SyncError::InvalidIdentifier {
                field: "room_id",
                ..
            })
        ));
    }

    let mut bad_seats = seats();
    bad_seats[2].display_name = "Pilot\u{FEFF}\x07".to_owned();
    assert!(matches!(
        AuthoritativeSyncCoordinator::new("clean-room", bad_seats, 10, 4),
        Err(SyncError::InvalidIdentifier {
            field: "display_name",
            ..
        })
    ));

    let s = seats();
    let mut c1 =
        AuthoritativeSyncCoordinator::new("sync-parity", s.clone(), 10, 4).expect("coord 1");
    let mut c2 =
        AuthoritativeSyncCoordinator::new("sync-parity", s.clone(), 10, 4).expect("coord 2");
    let p1 = c1.emit_full_checkpoint().expect("ckpt 1");
    let p2 = c2.emit_full_checkpoint().expect("ckpt 2");
    assert_eq!(p1, p2);
    for pkt in &p1 {
        assert!(verify_redaction(&s, pkt.envelope.recipient_seat, &pkt.views, false).is_ok());
    }
}
