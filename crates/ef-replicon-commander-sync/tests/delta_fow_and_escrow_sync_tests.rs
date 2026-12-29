//! Integration tests for Replicon delta-sync, FoW replication guard, monotonic
//! tick rejection, and Ante escrow safety invariants.

use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    REPLICON_POD_SEATS, accept_monotonic_delta_tick, build_replicated_pod_delta_bundle,
    project_seat_delta_for_recipient, should_replicate_hidden_zone,
    should_replicate_private_decklist,
};

fn make_auth_seat(seat: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat: seat,
        public_cards: vec![format!("PUBLIC_CMDR_{seat}")],
        hand_cards: vec![format!("CANARY_HAND_{seat}")],
        library_order: vec![format!("CANARY_LIB_{seat}")],
        face_down_cards: vec![format!("CANARY_MORPH_{seat}")],
        private_decklist: vec![format!("CANARY_DECK99_{seat}")],
        escrow: EscrowReplicationStatus {
            starter_decks_protected: 2,
            learned_designs_protected: 5,
            pending_satchel_units: 12,
            starters_at_risk: 0,
            designs_at_risk: 0,
        },
    }
}

fn make_pod() -> [AuthoritativeSeatDelta; REPLICON_POD_SEATS] {
    [
        make_auth_seat(0),
        make_auth_seat(1),
        make_auth_seat(2),
        make_auth_seat(3),
    ]
}

#[test]
fn enforces_monotonic_delta_ticks_and_rejects_stale_or_replayed() {
    let mut guard = DeltaSyncGuard::new();
    guard.accept_tick(0, 10).expect("initial tick");
    assert_eq!(guard.last_seen_tick(0), Some(10));

    // Replayed tick rejected.
    assert!(matches!(
        guard.accept_tick(0, 10),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 10,
            incoming_tick: 10
        })
    ));
    // Stale tick rejected.
    assert!(matches!(
        guard.accept_tick(0, 9),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 10,
            incoming_tick: 9
        })
    ));
    // Strictly newer tick accepted.
    guard.accept_tick(0, 11).expect("newer tick");
    assert_eq!(guard.last_seen_tick(0), Some(11));

    // Out-of-range seat rejected.
    assert!(matches!(
        guard.accept_tick(4, 1),
        Err(DeltaSyncError::SeatOutOfRange { seat: 4 })
    ));

    // Boundary check matching Harness 1.
    for (last, inc) in [(0u64, 0u64), (0, 1), (42, 41), (42, 42), (42, 43)] {
        assert_eq!(accept_monotonic_delta_tick(last, inc), inc > last);
    }
}

#[test]
fn redacts_hidden_zones_and_private_decklists_across_recipients_and_spectators() {
    let pod = make_pod();
    let mut guard = DeltaSyncGuard::new();
    let bundle = build_replicated_pod_delta_bundle(&mut guard, Some(0), 5, false, &pod)
        .expect("build bundle for seat 0");

    // Seat 0 sees its own hidden zones and private decklist.
    assert!(!bundle.seats[0].hidden_zones_redacted);
    assert!(!bundle.seats[0].private_decklist_redacted);
    assert_eq!(bundle.seats[0].hand_cards, vec!["CANARY_HAND_0"]);

    // Opponents 1, 2, 3 are fully redacted when decklists_visible == false.
    for opp in 1..REPLICON_POD_SEATS {
        let s = &bundle.seats[opp];
        assert!(s.hidden_zones_redacted);
        assert!(s.private_decklist_redacted);
        assert_eq!(s.hand_count, 1);
        assert_eq!(s.decklist_count, 1);
        assert!(!s.leaks_any_canary(&[
            "CANARY_HAND_1",
            "CANARY_LIB_1",
            "CANARY_MORPH_2",
            "CANARY_DECK99_3",
        ]));
    }

    // Even with decklists_visible == true, live hands/libraries/face-down stay hidden from opponents.
    let open_opp =
        project_seat_delta_for_recipient(&pod[1], Some(0), true).expect("open decklist opp");
    assert!(open_opp.hidden_zones_redacted);
    assert!(!open_opp.private_decklist_redacted);
    assert!(open_opp.hand_cards.is_empty());
    assert_eq!(open_opp.private_decklist, vec!["CANARY_DECK99_1"]);

    // Spectator with decklists_visible == false sees zero secrets.
    let spec = project_seat_delta_for_recipient(&pod[2], None, false).expect("spectator");
    assert!(spec.hidden_zones_redacted);
    assert!(spec.private_decklist_redacted);
    assert!(!spec.leaks_any_canary(&["CANARY_HAND_2", "CANARY_DECK99_2"]));

    // Exhaustive spot check matching Harness 2.
    for owner in 0u8..4 {
        for rec in [None, Some(0), Some(1), Some(2), Some(3)] {
            for vis in [false, true] {
                if rec != Some(owner) {
                    assert!(!should_replicate_hidden_zone(owner, rec));
                    if !vis {
                        assert!(!should_replicate_private_decklist(owner, rec, vis));
                    }
                }
            }
        }
    }
}

#[test]
fn rejects_escrow_replication_if_starters_or_learned_designs_at_risk() {
    let mut bad = make_auth_seat(0);
    bad.escrow.starters_at_risk = 1;
    assert!(matches!(
        project_seat_delta_for_recipient(&bad, Some(0), false),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 1,
            designs_at_risk: 0
        })
    ));

    bad.escrow.starters_at_risk = 0;
    bad.escrow.designs_at_risk = 1;
    assert!(matches!(
        project_seat_delta_for_recipient(&bad, Some(0), false),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 0,
            designs_at_risk: 1
        })
    ));
}
