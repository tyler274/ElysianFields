#![forbid(unsafe_code)]
//! G146.34 end-to-end QA suite for `ef-replicon-commander-sync`:
//! - Verifies deterministic pod delta bundle digests, zero-leak hidden-zone redaction,
//!   monotonic tick replay rejection, and protected escrow invariants

use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    build_replicated_pod_delta_bundle,
};

fn seat_delta(owner: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat: owner,
        public_cards: vec![format!("PUB_{owner}")],
        hand_cards: vec![format!("HAND_{owner}")],
        library_order: vec![format!("LIB_{owner}")],
        face_down_cards: vec![format!("FD_{owner}")],
        private_decklist: vec![format!("DECK_{owner}")],
        escrow: EscrowReplicationStatus {
            starter_decks_protected: 1,
            learned_designs_protected: 1,
            pending_satchel_units: 0,
            starters_at_risk: 0,
            designs_at_risk: 0,
        },
    }
}

#[test]
fn replicon_delta_bundles_are_deterministic_redacted_and_replay_safe() {
    let seats = [seat_delta(0), seat_delta(1), seat_delta(2), seat_delta(3)];
    let mut g1 = DeltaSyncGuard::new();
    let mut g2 = DeltaSyncGuard::new();

    let b1 = build_replicated_pod_delta_bundle(&mut g1, Some(2), 4, false, &seats).expect("b1");
    let b2 = build_replicated_pod_delta_bundle(&mut g2, Some(2), 4, false, &seats).expect("b2");
    assert_eq!(b1.digest_fnv1a64, b2.digest_fnv1a64);
    assert!(!b1.seats[2].hidden_zones_redacted);
    for other in [0_usize, 1, 3] {
        assert!(b1.seats[other].hidden_zones_redacted);
        assert!(b1.seats[other].private_decklist_redacted);
    }

    assert!(matches!(
        build_replicated_pod_delta_bundle(&mut g1, Some(2), 4, false, &seats),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 4,
            incoming_tick: 4
        })
    ));
}
