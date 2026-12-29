#![forbid(unsafe_code)]
//! Regression tests for `ef-replicon-commander-sync` security and atomicity hardening.

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, CommanderNetAction, DeltaSyncError, DeltaSyncGuard,
    EscrowReplicationStatus, NetTargetRef, PrivateHiddenDealTerms, PrivateOwnerDecklist,
    REPLICON_POD_SEATS, SeatVisibilityFilter, SecretCanary, SecurityAuditLog,
    SecurityViolationKind, SyncError, TurnAuthorityState, ValidatedActionQueue, audit_wire_matrix,
    build_privacy_sync_server_app, build_replicated_pod_delta_bundle, connect_and_authorize_seat,
};
use ef_table_chat_whispers::{SEAT_0, SEAT_1};

fn clean_seat_delta(seat: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat: seat,
        public_cards: vec!["Sol Ring".to_owned()],
        hand_cards: vec![format!("SECRET-HAND-{seat}")],
        library_order: vec![format!("SECRET-LIB-{seat}")],
        face_down_cards: vec![format!("SECRET-FD-{seat}")],
        private_decklist: vec![format!("SECRET-DECK-{seat}")],
        escrow: EscrowReplicationStatus::default(),
    }
}

#[test]
fn build_replicated_pod_delta_bundle_is_atomic_on_escrow_violation() {
    let mut guard = DeltaSyncGuard::new();
    let mut seats = [
        clean_seat_delta(0),
        clean_seat_delta(1),
        clean_seat_delta(2),
        clean_seat_delta(3),
    ];
    seats[2].escrow = EscrowReplicationStatus {
        starter_decks_protected: 1,
        learned_designs_protected: 1,
        pending_satchel_units: 0,
        starters_at_risk: 1,
        designs_at_risk: 0,
    };

    let err = build_replicated_pod_delta_bundle(&mut guard, Some(0), 5, false, &seats)
        .expect_err("escrow violation must reject bundle");
    assert_eq!(
        err,
        DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 1,
            designs_at_risk: 0,
        }
    );
    // Tick cursor must remain unmutated so retrying at tick 5 succeeds after repair.
    assert_eq!(guard.last_seen_tick(0), Some(0));

    seats[2].escrow.starters_at_risk = 0;
    let bundle = build_replicated_pod_delta_bundle(&mut guard, Some(0), 5, false, &seats)
        .expect("clean retry at same tick must succeed");
    assert_eq!(bundle.tick, 5);
    assert_eq!(guard.last_seen_tick(0), Some(5));
    assert_eq!(bundle.seats.len(), REPLICON_POD_SEATS);
    assert!(!bundle.seats[1].leaks_any_canary(&["SECRET-HAND-1", "SECRET-DECK-1"]));
    assert!(
        bundle.seats[0]
            .hand_cards
            .contains(&"SECRET-HAND-0".to_owned())
    );
}

#[test]
fn audit_wire_matrix_handles_out_of_range_seat_index_without_shift_overflow() {
    let canary = SecretCanary {
        label: "seat0_hand".to_owned(),
        bytes: b"CANARY-SEAT0".to_vec(),
        authorized_seat_mask: 0b0001,
    };

    // Out-of-range seat indices (8 and 255) must never wrap onto seat 0 or panic.
    let clients = vec![
        ("seat-8".to_owned(), Some(8_u8), b"CANARY-SEAT0".as_slice()),
        ("seat-255".to_owned(), Some(u8::MAX), b"clean".as_slice()),
    ];
    let err = audit_wire_matrix(&clients, &[canary], true)
        .expect_err("seat 8 must be treated as unauthorized and catch canary leak");
    match err {
        SyncError::CanaryLeak { viewer, label, .. } => {
            assert_eq!(viewer, "seat-8");
            assert_eq!(label, "seat0_hand");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn tier2_filter_guard_quarantines_decklist_and_deal_terms_missing_filter() {
    let mut app = build_privacy_sync_server_app();

    let deck_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SeatVisibilityFilter::owner_only(SEAT_0),
            PrivateOwnerDecklist {
                seat: SEAT_0,
                commander_names: vec!["Cmdr".to_owned()],
                decklist_card_names: vec!["Secret Card".to_owned()],
                validation_messages: Vec::new(),
            },
        ))
        .id();
    let deal_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SeatVisibilityFilter::whisper(SEAT_0, SEAT_1),
            PrivateHiddenDealTerms {
                deal_id: 7,
                participant_mask: 0b0011,
                summary: "Secret Treaty".to_owned(),
                promised_card_ids: vec![101],
                promised_gem_lot_ids: Vec::new(),
            },
        ))
        .id();

    app.world_mut()
        .entity_mut(deck_entity)
        .remove::<SeatVisibilityFilter>();
    app.world_mut()
        .entity_mut(deal_entity)
        .remove::<SeatVisibilityFilter>();

    app.update();

    for entity in [deck_entity, deal_entity] {
        assert!(app.world().entity(entity).get::<Replicated>().is_none());
        let filter = app
            .world()
            .entity(entity)
            .get::<SeatVisibilityFilter>()
            .expect("quarantine must attach fail-closed filter");
        assert_eq!(*filter, SeatVisibilityFilter::server_only());
    }

    let audit = app.world().resource::<SecurityAuditLog>();
    let missing_filter_count = audit
        .events()
        .iter()
        .filter(|e| e.kind == SecurityViolationKind::Tier2MissingFilterViolation)
        .count();
    assert_eq!(missing_filter_count, 2);
}

#[test]
fn target_visibility_blocks_unauthorized_decklist_and_deal_terms_peek() {
    let mut app = build_privacy_sync_server_app();
    let client1 = connect_and_authorize_seat(&mut app, SEAT_1);
    app.world_mut()
        .resource_mut::<TurnAuthorityState>()
        .priority_seat = Some(SEAT_1);
    app.world_mut()
        .resource_mut::<TurnAuthorityState>()
        .active_seat = SEAT_1;

    let deck_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SeatVisibilityFilter::owner_only(SEAT_0),
            PrivateOwnerDecklist {
                seat: SEAT_0,
                commander_names: vec!["Cmdr".to_owned()],
                decklist_card_names: vec!["Hidden Deck Card".to_owned()],
                validation_messages: Vec::new(),
            },
        ))
        .id();
    let deal_entity = app
        .world_mut()
        .spawn((
            Replicated,
            SeatVisibilityFilter::owner_only(SEAT_0),
            PrivateHiddenDealTerms {
                deal_id: 9,
                participant_mask: 0b0001,
                summary: "Private Deal".to_owned(),
                promised_card_ids: vec![5],
                promised_gem_lot_ids: Vec::new(),
            },
        ))
        .id();

    for target_entity in [deck_entity, deal_entity] {
        app.world_mut().trigger(FromClient {
            client_id: ClientId::Client(client1),
            message: CommanderNetAction::CastSpell {
                claimed_seat: SEAT_1.index(),
                card_entity_bits: 0,
                targets: vec![NetTargetRef::PublicEntity(target_entity.to_bits())],
                is_instant_speed: true,
            },
        });
    }

    assert!(
        app.world()
            .resource::<ValidatedActionQueue>()
            .accepted
            .is_empty()
    );
    let peek_violations = app
        .world()
        .resource::<SecurityAuditLog>()
        .events()
        .iter()
        .filter(|e| e.kind == SecurityViolationKind::HiddenZoneTargetPeek)
        .count();
    assert_eq!(peek_violations, 2);
}
