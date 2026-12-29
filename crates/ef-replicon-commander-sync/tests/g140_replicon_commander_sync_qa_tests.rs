#![forbid(unsafe_code)]

use ef_commander_lobby::DecklistPrivacyMode;
use ef_replicon_commander_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT, REPLICON_POD_SEATS, ReplicatedPodDeltaBundle,
    SeatVisibilityFilter, accept_monotonic_delta_tick, build_replicated_pod_delta_bundle,
    can_wire_expose_deal_terms, can_wire_expose_decklist_card,
    model_decklist_wire_projection_holds, model_hidden_deal_wire_projection_holds,
    project_seat_delta_for_recipient, should_replicate_hidden_zone,
    should_replicate_private_decklist,
};
use ef_table_chat_whispers::SeatId;

fn make_seat_delta(seat: u8) -> AuthoritativeSeatDelta {
    AuthoritativeSeatDelta {
        owner_seat: seat,
        public_cards: vec![format!("PUB_CMD_{seat}")],
        hand_cards: vec![format!("SECRET_HAND_{seat}")],
        library_order: vec![format!("SECRET_LIB_{seat}")],
        face_down_cards: vec![format!("SECRET_MORPH_{seat}")],
        private_decklist: vec![format!("SECRET_DECK_{seat}")],
        escrow: EscrowReplicationStatus {
            starter_decks_protected: 2,
            learned_designs_protected: 4,
            pending_satchel_units: 7,
            starters_at_risk: 0,
            designs_at_risk: 0,
        },
    }
}

fn make_pod() -> [AuthoritativeSeatDelta; REPLICON_POD_SEATS] {
    [
        make_seat_delta(0),
        make_seat_delta(1),
        make_seat_delta(2),
        make_seat_delta(3),
    ]
}

#[test]
fn channel_separation_seat_visibility_masks_and_hidden_info_redaction() {
    assert_eq!(PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT, 2);

    let [s0, s1, s2, s3] = SeatId::ALL;

    let server_only = SeatVisibilityFilter::server_only();
    assert_eq!(server_only.raw_mask(), 0);
    for seat in SeatId::ALL {
        assert!(!server_only.allows_seat(seat));
    }

    let owner_s1 = SeatVisibilityFilter::owner_only(s1);
    assert!(owner_s1.allows_seat(s1));
    assert!(!owner_s1.allows_seat(s0));
    assert!(!owner_s1.allows_seat(s2));
    assert!(!owner_s1.allows_seat(s3));

    let whisper = SeatVisibilityFilter::whisper(s0, s2);
    assert!(whisper.allows_seat(s0));
    assert!(whisper.allows_seat(s2));
    assert!(!whisper.allows_seat(s1));
    assert!(!whisper.allows_seat(s3));

    let alliance = SeatVisibilityFilter::alliance(&[s0, s1]).expect("valid alliance");
    assert_eq!(alliance.authorized_seats(), vec![s0, s1]);
    let revoked = alliance.revoke_seat(s1);
    assert_eq!(revoked.authorized_seats(), vec![s0]);
    let granted = revoked.grant_seat(s3);
    assert_eq!(granted.authorized_seats(), vec![s0, s3]);

    for mode in [
        DecklistPrivacyMode::HostValidationOnly,
        DecklistPrivacyMode::RevealCommandersOnly,
        DecklistPrivacyMode::FullOpenDecklists,
    ] {
        for owner in 0u8..4 {
            for viewer in [None, Some(0), Some(1), Some(2), Some(3)] {
                assert!(model_decklist_wire_projection_holds(mode, owner, viewer));
            }
        }
    }
    assert!(!can_wire_expose_decklist_card(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        Some(0),
    ));
    assert!(can_wire_expose_decklist_card(
        DecklistPrivacyMode::HostValidationOnly,
        1,
        Some(1),
    ));
    assert!(can_wire_expose_decklist_card(
        DecklistPrivacyMode::FullOpenDecklists,
        1,
        Some(0),
    ));
    let mask_0_and_2 = (1_u8 << 0) | (1_u8 << 2);
    assert!(!can_wire_expose_deal_terms(mask_0_and_2, false, Some(1)));
    assert!(can_wire_expose_deal_terms(mask_0_and_2, false, Some(2)));
    assert!(!can_wire_expose_deal_terms(mask_0_and_2, false, None));
    assert!(can_wire_expose_deal_terms(mask_0_and_2, true, None));
    assert!(model_hidden_deal_wire_projection_holds(
        mask_0_and_2,
        false,
        Some(1),
    ));
    assert!(model_hidden_deal_wire_projection_holds(
        mask_0_and_2,
        false,
        None,
    ));
}

#[test]
fn per_seat_delta_redaction_and_escrow_protection_guards() {
    let pod = make_pod();
    let all_canaries = [
        "SECRET_HAND_0",
        "SECRET_LIB_0",
        "SECRET_MORPH_0",
        "SECRET_DECK_0",
        "SECRET_HAND_1",
        "SECRET_LIB_1",
        "SECRET_MORPH_1",
        "SECRET_DECK_1",
        "SECRET_HAND_2",
        "SECRET_LIB_2",
        "SECRET_MORPH_2",
        "SECRET_DECK_2",
        "SECRET_HAND_3",
        "SECRET_LIB_3",
        "SECRET_MORPH_3",
        "SECRET_DECK_3",
    ];

    for recipient in 0..REPLICON_POD_SEATS {
        let mut guard = DeltaSyncGuard::new();
        let rec_u8 = u8::try_from(recipient).expect("seat fits u8");
        let bundle = build_replicated_pod_delta_bundle(&mut guard, Some(rec_u8), 10, false, &pod)
            .expect("bundle builds");
        for seat in 0..REPLICON_POD_SEATS {
            if seat == recipient {
                assert!(!bundle.seats[seat].hidden_zones_redacted);
                assert!(!bundle.seats[seat].private_decklist_redacted);
            } else {
                assert!(bundle.seats[seat].hidden_zones_redacted);
                assert!(bundle.seats[seat].private_decklist_redacted);
                assert!(!bundle.seats[seat].leaks_any_canary(&all_canaries));
                assert_eq!(bundle.seats[seat].hand_count, 1);
                assert_eq!(bundle.seats[seat].decklist_count, 1);
            }
        }
    }

    let spectator_bundle = {
        let mut guard = DeltaSyncGuard::new();
        build_replicated_pod_delta_bundle(&mut guard, None, 10, false, &pod)
            .expect("spectator bundle")
    };
    for seat in &spectator_bundle.seats {
        assert!(seat.hidden_zones_redacted);
        assert!(seat.private_decklist_redacted);
        assert!(!seat.leaks_any_canary(&all_canaries));
    }

    for owner in 0u8..4 {
        for rec in [None, Some(0), Some(1), Some(2), Some(3)] {
            if rec != Some(owner) {
                assert!(!should_replicate_hidden_zone(owner, rec));
                assert!(!should_replicate_private_decklist(owner, rec, false));
            }
        }
    }

    let mut bad_escrow = make_seat_delta(0);
    bad_escrow.escrow.starters_at_risk = 1;
    assert!(matches!(
        project_seat_delta_for_recipient(&bad_escrow, Some(0), false),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 1,
            designs_at_risk: 0,
        })
    ));
    bad_escrow.escrow.starters_at_risk = 0;
    bad_escrow.escrow.designs_at_risk = 2;
    assert!(matches!(
        project_seat_delta_for_recipient(&bad_escrow, Some(0), false),
        Err(DeltaSyncError::ProtectedEscrowViolation {
            starters_at_risk: 0,
            designs_at_risk: 2,
        })
    ));
}

#[test]
fn reconnect_monotonic_sequence_bounds_and_deterministic_bundle_json() {
    let mut guard = DeltaSyncGuard::new();
    guard.accept_tick(0, 1).expect("tick 1");
    assert_eq!(guard.last_seen_tick(0), Some(1));
    assert!(matches!(
        guard.accept_tick(0, 1),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 1,
            incoming_tick: 1,
        })
    ));
    assert!(matches!(
        guard.accept_tick(0, 0),
        Err(DeltaSyncError::StaleOrReplayedTick {
            last_seen_tick: 1,
            incoming_tick: 0,
        })
    ));
    guard.accept_tick(0, u64::MAX).expect("max tick");
    assert!(matches!(
        guard.accept_tick(0, u64::MAX),
        Err(DeltaSyncError::StaleOrReplayedTick { .. })
    ));
    assert!(matches!(
        guard.accept_tick(4, 1),
        Err(DeltaSyncError::SeatOutOfRange { seat: 4 })
    ));
    assert!(!accept_monotonic_delta_tick(0, 0));
    assert!(accept_monotonic_delta_tick(0, 1));
    assert!(!accept_monotonic_delta_tick(u64::MAX, u64::MAX));

    let pod = make_pod();
    let mut ga = DeltaSyncGuard::new();
    let mut gb = DeltaSyncGuard::new();
    let ba = build_replicated_pod_delta_bundle(&mut ga, Some(2), 7, false, &pod).expect("bundle a");
    let bb = build_replicated_pod_delta_bundle(&mut gb, Some(2), 7, false, &pod).expect("bundle b");
    assert_eq!(ba, bb);

    let json_a = serde_json::to_string(&ba).expect("serialize a");
    let json_b = serde_json::to_string(&bb).expect("serialize b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    let restored: ReplicatedPodDeltaBundle =
        serde_json::from_str(&json_a).expect("deserialize bundle");
    assert_eq!(restored, ba);
}
