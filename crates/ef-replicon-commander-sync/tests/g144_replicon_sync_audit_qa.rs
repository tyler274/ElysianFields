#![forbid(unsafe_code)]

use ef_commander_lobby::DecklistPrivacyMode;
use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    REPLICON_POD_SEATS, accept_monotonic_delta_tick, build_replicated_pod_delta_bundle,
    can_wire_expose_deal_terms, can_wire_expose_decklist_card, project_seat_delta_for_recipient,
    should_replicate_hidden_zone, should_replicate_private_decklist,
};

fn sample_seat_delta(owner_seat: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat,
        public_cards: vec![format!("public-cmd-{owner_seat}")],
        hand_cards: vec![format!("secret-hand-{owner_seat}")],
        library_order: vec![format!("secret-lib-{owner_seat}")],
        face_down_cards: vec![format!("secret-morph-{owner_seat}")],
        private_decklist: vec![format!("secret-deck-{owner_seat}")],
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
fn hidden_zone_and_decklist_visibility_separate_players_and_spectators() {
    for owner in 0..REPLICON_POD_SEATS as u8 {
        assert!(should_replicate_hidden_zone(owner, Some(owner)));
        assert!(!should_replicate_hidden_zone(owner, None));
        assert!(should_replicate_private_decklist(owner, Some(owner), false));
        assert!(!should_replicate_private_decklist(owner, None, false));
        assert!(should_replicate_private_decklist(owner, None, true));

        for other in 0..REPLICON_POD_SEATS as u8 {
            if other != owner {
                assert!(!should_replicate_hidden_zone(owner, Some(other)));
                assert!(!should_replicate_private_decklist(
                    owner,
                    Some(other),
                    false
                ));
                assert!(should_replicate_private_decklist(owner, Some(other), true));
            }
        }
    }
}

#[test]
fn projected_delta_redacts_opponent_and_spectator_canaries_and_rejects_escrow_risk() {
    let seats = [
        sample_seat_delta(0),
        sample_seat_delta(1),
        sample_seat_delta(2),
        sample_seat_delta(3),
    ];

    for (owner, seat_delta) in seats.iter().enumerate() {
        let canaries = [
            format!("secret-hand-{owner}"),
            format!("secret-lib-{owner}"),
            format!("secret-morph-{owner}"),
            format!("secret-deck-{owner}"),
        ];
        let canary_refs: Vec<&str> = canaries.iter().map(String::as_str).collect();

        let owner_view =
            project_seat_delta_for_recipient(seat_delta, Some(owner as u8), false).expect("ok");
        assert!(!owner_view.hidden_zones_redacted);
        assert_eq!(owner_view.hand_cards.len(), 1);

        let spectator_view = project_seat_delta_for_recipient(seat_delta, None, false).expect("ok");
        assert!(spectator_view.hidden_zones_redacted);
        assert!(spectator_view.private_decklist_redacted);
        assert!(!spectator_view.leaks_any_canary(&canary_refs));

        for viewer in 0..REPLICON_POD_SEATS as u8 {
            if viewer != owner as u8 {
                let opp_view =
                    project_seat_delta_for_recipient(seat_delta, Some(viewer), false).expect("ok");
                assert!(!opp_view.leaks_any_canary(&canary_refs));
            }
        }
    }

    let mut unsafe_seat = sample_seat_delta(0);
    unsafe_seat.escrow.starters_at_risk = 1;
    assert!(matches!(
        project_seat_delta_for_recipient(&unsafe_seat, Some(0), false),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 1,
            designs_at_risk: 0
        })
    ));
}

#[test]
fn monotonic_delta_tick_guard_rejects_replay_and_out_of_range_seats() {
    assert!(!accept_monotonic_delta_tick(5, 5));
    assert!(!accept_monotonic_delta_tick(5, 4));
    assert!(accept_monotonic_delta_tick(5, 6));

    let seats = [
        sample_seat_delta(0),
        sample_seat_delta(1),
        sample_seat_delta(2),
        sample_seat_delta(3),
    ];
    let mut guard = DeltaSyncGuard::new();
    let b1 =
        build_replicated_pod_delta_bundle(&mut guard, Some(1), 10, false, &seats).expect("tick 10");
    assert_eq!(b1.tick, 10);
    assert_ne!(b1.digest_fnv1a64, 0);

    assert!(matches!(
        build_replicated_pod_delta_bundle(&mut guard, Some(1), 10, false, &seats),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 10,
            incoming_tick: 10
        })
    ));
    assert!(matches!(
        build_replicated_pod_delta_bundle(&mut guard, Some(4), 11, false, &seats),
        Err(DeltaSyncError::SeatOutOfRange { seat: 4 })
    ));
}

#[test]
fn wire_exposure_predicates_gate_decklist_privacy_and_hidden_deal_terms() {
    assert!(can_wire_expose_decklist_card(
        DecklistPrivacyMode::HostValidationOnly,
        2,
        Some(2)
    ));
    assert!(!can_wire_expose_decklist_card(
        DecklistPrivacyMode::HostValidationOnly,
        2,
        Some(1)
    ));
    assert!(!can_wire_expose_decklist_card(
        DecklistPrivacyMode::RevealCommandersOnly,
        2,
        None
    ));
    assert!(can_wire_expose_decklist_card(
        DecklistPrivacyMode::FullOpenDecklists,
        2,
        None
    ));

    // Only seats 0 and 2 are participants (0b0101), unrevealed.
    assert!(can_wire_expose_deal_terms(0b0101, false, Some(0)));
    assert!(can_wire_expose_deal_terms(0b0101, false, Some(2)));
    assert!(!can_wire_expose_deal_terms(0b0101, false, Some(1)));
    assert!(!can_wire_expose_deal_terms(0b0101, false, None));
    assert!(!can_wire_expose_deal_terms(0b1111_0000, false, Some(4)));
    assert!(can_wire_expose_deal_terms(0b0101, true, None));
}
