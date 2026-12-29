//! G142.33 QA regression tests for `ef-replicon-commander-sync` covering:
//! - 4-player Commander priority holding / auto-pass sync via `advance_priority_and_sync`.
//! - Closed-decklist redaction, zero hidden-hand/library/face-down leakage across all
//!   4 seats and spectators, stale/replayed tick rejection, and atomic escrow guards.
//! - Exhaustive wire exposure truth tables and `audit_wire_matrix` missing-delivery checks.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_lobby::{
    DecklistPrivacyMode, PriorityHoldReason, PriorityRoundOutcome, SeatLegalActionSummary,
};
use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    PublicAutoPassStatus, REPLICON_POD_SEATS, SecretCanary, SyncError, advance_priority_and_sync,
    audit_wire_matrix, build_privacy_sync_server_app, build_replicated_pod_delta_bundle,
    can_wire_expose_deal_terms, can_wire_expose_decklist_card, init_autopass_status_entities,
    seat_to_player_id,
};
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId};

fn make_seat_delta(seat: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat: seat,
        public_cards: vec![format!("PUBLIC-{seat}")],
        hand_cards: vec![format!("HAND-CANARY-{seat}")],
        library_order: vec![format!("LIB-CANARY-{seat}")],
        face_down_cards: vec![format!("FD-CANARY-{seat}")],
        private_decklist: vec![format!("DECK-CANARY-{seat}")],
        escrow: EscrowReplicationStatus {
            starter_decks_protected: 1,
            learned_designs_protected: 2,
            pending_satchel_units: 3,
            starters_at_risk: 0,
            designs_at_risk: 0,
        },
    }
}

#[test]
fn autopass_sync_holds_priority_for_players_with_legal_actions() {
    let mut app = build_privacy_sync_server_app();
    let entities = init_autopass_status_entities(app.world_mut());
    assert_eq!(entities.len(), REPLICON_POD_SEATS);

    // Seat 0 and Seat 1 have no legal actions; Seat 2 has 1 instant-speed action.
    let mut legal: BTreeMap<SeatId, SeatLegalActionSummary> = BTreeMap::new();
    let _ = legal.insert(SEAT_0, SeatLegalActionSummary::none());
    let _ = legal.insert(SEAT_1, SeatLegalActionSummary::none());
    let _ = legal.insert(SEAT_2, SeatLegalActionSummary::new(1, 0));
    let _ = legal.insert(SEAT_3, SeatLegalActionSummary::none());

    let trace = advance_priority_and_sync(app.world_mut(), SEAT_0, &legal);
    assert_eq!(
        trace.outcome,
        PriorityRoundOutcome::WaitingForSeat {
            seat: seat_to_player_id(SEAT_2),
            reason: PriorityHoldReason::HasLegalActions {
                total_legal_actions: 1,
            },
        }
    );

    let s0 = app
        .world()
        .entity(entities[&SEAT_0])
        .get::<PublicAutoPassStatus>()
        .expect("seat 0 autopass status");
    let s2 = app
        .world()
        .entity(entities[&SEAT_2])
        .get::<PublicAutoPassStatus>()
        .expect("seat 2 autopass status");
    assert!(s0.last_auto_passed);
    assert!(!s2.last_auto_passed);
}

#[test]
fn closed_decklist_delta_bundle_redacts_hidden_zones_and_seals_deterministic_digests() {
    let auth = [
        make_seat_delta(0),
        make_seat_delta(1),
        make_seat_delta(2),
        make_seat_delta(3),
    ];

    // Closed decklists: verify every seat 0..4 and spectator (None).
    for recipient in [Some(0u8), Some(1), Some(2), Some(3), None] {
        let mut g1 = DeltaSyncGuard::new();
        let mut g2 = DeltaSyncGuard::new();
        let b1 = build_replicated_pod_delta_bundle(&mut g1, recipient, 1, false, &auth)
            .expect("closed bundle 1");
        let b2 = build_replicated_pod_delta_bundle(&mut g2, recipient, 1, false, &auth)
            .expect("closed bundle 2");
        assert_eq!(b1.digest_fnv1a64, b2.digest_fnv1a64);
        assert_eq!(b1, b2);

        for seat_idx in 0..REPLICON_POD_SEATS {
            let delta = &b1.seats[seat_idx];
            assert_eq!(delta.hand_count, 1);
            assert_eq!(delta.library_count, 1);
            assert_eq!(delta.face_down_count, 1);
            assert_eq!(delta.decklist_count, 1);

            let hand_c = format!("HAND-CANARY-{seat_idx}");
            let lib_c = format!("LIB-CANARY-{seat_idx}");
            let fd_c = format!("FD-CANARY-{seat_idx}");
            let deck_c = format!("DECK-CANARY-{seat_idx}");
            if recipient == Some(seat_idx as u8) {
                assert!(!delta.hidden_zones_redacted);
                assert!(!delta.private_decklist_redacted);
                assert!(delta.hand_cards.contains(&hand_c));
                assert!(delta.private_decklist.contains(&deck_c));
            } else {
                assert!(delta.hidden_zones_redacted);
                assert!(delta.private_decklist_redacted);
                assert!(!delta.leaks_any_canary(&[&hand_c, &lib_c, &fd_c, &deck_c]));
            }
        }
    }

    // Open decklists expose ONLY private_decklist, never hidden hand/library/face_down.
    let mut g_open = DeltaSyncGuard::new();
    let open = build_replicated_pod_delta_bundle(&mut g_open, None, 1, true, &auth)
        .expect("open spectator bundle");
    for seat_idx in 0..REPLICON_POD_SEATS {
        let delta = &open.seats[seat_idx];
        assert!(delta.hidden_zones_redacted);
        assert!(!delta.private_decklist_redacted);
        let hand_c = format!("HAND-CANARY-{seat_idx}");
        let lib_c = format!("LIB-CANARY-{seat_idx}");
        let fd_c = format!("FD-CANARY-{seat_idx}");
        let deck_c = format!("DECK-CANARY-{seat_idx}");
        assert!(!delta.leaks_any_canary(&[&hand_c, &lib_c, &fd_c]));
        assert!(delta.private_decklist.contains(&deck_c));
    }
}

#[test]
fn delta_sync_guard_rejects_stale_ticks_oob_seats_and_designs_at_risk() {
    let mut auth = [
        make_seat_delta(0),
        make_seat_delta(1),
        make_seat_delta(2),
        make_seat_delta(3),
    ];
    let mut guard = DeltaSyncGuard::new();

    // Out-of-range seat rejected.
    assert_eq!(
        build_replicated_pod_delta_bundle(&mut guard, Some(4), 1, false, &auth),
        Err(DeltaSyncError::SeatOutOfRange { seat: 4 })
    );
    assert_eq!(
        guard.accept_tick(4, 1),
        Err(DeltaSyncError::SeatOutOfRange { seat: 4 })
    );
    assert_eq!(guard.last_seen_tick(4), None);

    // Learned gem designs at risk fail atomically without advancing tick cursor.
    auth[1].escrow.designs_at_risk = 1;
    assert_eq!(
        build_replicated_pod_delta_bundle(&mut guard, Some(0), 7, false, &auth),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 0,
            designs_at_risk: 1,
        })
    );
    assert_eq!(guard.last_seen_tick(0), Some(0));

    auth[1].escrow.designs_at_risk = 0;
    assert!(build_replicated_pod_delta_bundle(&mut guard, Some(0), 7, false, &auth).is_ok());
    assert_eq!(guard.last_seen_tick(0), Some(7));

    // Replayed (==) and stale (<) ticks rejected.
    for bad_tick in [0u64, 6, 7] {
        assert_eq!(
            build_replicated_pod_delta_bundle(&mut guard, Some(0), bad_tick, false, &auth),
            Err(DeltaSyncError::StaleOrReplayedTick {
                last_seen_tick: 7,
                incoming_tick: bad_tick,
            })
        );
    }
}

#[test]
fn wire_exposure_predicates_and_missing_authorized_delivery_fail_closed() {
    for mode in [
        DecklistPrivacyMode::HostValidationOnly,
        DecklistPrivacyMode::RevealCommandersOnly,
    ] {
        assert!(can_wire_expose_decklist_card(mode, 0, Some(0)));
        assert!(!can_wire_expose_decklist_card(mode, 0, Some(1)));
        assert!(!can_wire_expose_decklist_card(mode, 0, None));
    }
    assert!(can_wire_expose_decklist_card(
        DecklistPrivacyMode::FullOpenDecklists,
        0,
        None
    ));

    // High bits in participant_mask cannot expose unrevealed deal terms to spectators or seat >= 4.
    assert!(!can_wire_expose_deal_terms(u8::MAX, false, None));
    assert!(!can_wire_expose_deal_terms(u8::MAX, false, Some(4)));
    assert!(can_wire_expose_deal_terms(0b0011, false, Some(1)));
    assert!(!can_wire_expose_deal_terms(0b0011, false, Some(2)));
    assert!(can_wire_expose_deal_terms(0, true, None));

    // Missing authorized delivery fails closed when require_authorized_delivery == true.
    let canary = SecretCanary {
        label: "own_hand".to_owned(),
        bytes: b"MY-CARD".to_vec(),
        authorized_seat_mask: 0b0001,
    };
    let clients = vec![
        ("seat-0".to_owned(), Some(0u8), b"empty".as_slice()),
        ("spectator".to_owned(), None, b"clean".as_slice()),
    ];
    let err = audit_wire_matrix(&clients, &[canary], true)
        .expect_err("missing authorized canary must fail closed");
    assert!(matches!(
        err,
        SyncError::CanaryLeak { label, viewer, .. }
            if label == "MISSING_AUTHORIZED:own_hand" && viewer == "seat-0"
    ));
}
