#![forbid(unsafe_code)]

use ef_commander_politics_hud::{
    BoundedDealRecord, DealBoundsError, DealKind, DealStatus, GoadBinding, MAX_DEAL_DURATION_TURNS,
    MIN_DEAL_DURATION_TURNS, PoliticsActionKind, PoliticsHudController, PoliticsHudError,
    PoliticsHudSnapshot, SeatBoardInput, TableThreatRadar, assign_crown_exclusive_pure,
    compute_politics_bounds_digest, count_crown_holders_pure, hash_digest, is_deal_expired_pure,
    is_goaded_attack_legal_pure, showcase_commander_politics_hud, transfer_crown_on_damage_pure,
    validate_deal_duration_pure, validate_goad_cast_pure, verify_trackers_crown_conservation,
};

#[test]
fn pod_state_bounds_formatting_and_invalid_inputs_fail_closed() {
    for bad in [0, 1, 9, u8::MAX] {
        let err = PoliticsHudController::new(bad).unwrap_err();
        assert_eq!(err, PoliticsHudError::InvalidSeatCount { seat_count: bad });
        assert!(err.to_string().is_ascii());
    }
    for ok in 2..=8 {
        let hud = PoliticsHudController::new(ok).unwrap();
        assert_eq!(hud.seat_count(), ok);
        assert_eq!(hud.current_turn(), 1);
    }

    let mut hud = PoliticsHudController::new_commander_pod();
    assert!(matches!(
        hud.update_seat_board(SeatBoardInput::starting_commander(4)),
        Err(PoliticsHudError::InvalidSeat {
            seat: 4,
            seat_count: 4
        })
    ));
    assert_eq!(
        hud.propose_deal(1, 1, DealKind::MutualDrawPact),
        Err(PoliticsHudError::SameSeat { seat: 1 })
    );
    assert_eq!(
        hud.propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 0 }),
        Err(PoliticsHudError::InvalidTurnDuration { turns: 0 })
    );
    assert_eq!(
        hud.propose_deal(
            0,
            1,
            DealKind::CustomRule0Deal {
                summary: "   ".to_owned(),
            }
        ),
        Err(PoliticsHudError::EmptySummary)
    );
    assert_eq!(
        hud.accept_deal(999, 1),
        Err(PoliticsHudError::DealNotFound { deal_id: 999 })
    );

    let deal_id = hud
        .propose_deal(0, 2, DealKind::TargetRemovalPact { target_seat: 3 })
        .unwrap();
    assert_eq!(
        hud.decline_deal(deal_id, 1),
        Err(PoliticsHudError::NotDealCounterparty {
            deal_id,
            actor: 1,
            expected: 2,
        })
    );
    assert_eq!(
        hud.decline_deal(deal_id, 2).unwrap().status,
        DealStatus::Declined
    );
    assert!(matches!(
        hud.accept_deal(deal_id, 2),
        Err(PoliticsHudError::InvalidDealState {
            expected: "pending",
            ..
        })
    ));

    // Formatting labels are exact and strictly pure ASCII.
    let deals = [
        (
            DealKind::NonAggressionTruce { turns: 3 },
            "truce(3t)",
            Some(3),
        ),
        (
            DealKind::TargetRemovalPact { target_seat: 2 },
            "removal_pact(seat_2)",
            None,
        ),
        (DealKind::MutualDrawPact, "mutual_draw_pact", None),
        (
            DealKind::CustomRule0Deal {
                summary: "no fast mana".to_owned(),
            },
            "rule0(no fast mana)",
            None,
        ),
    ];
    for (kind, expected_label, expected_dur) in deals {
        let label = kind.label();
        assert_eq!(label, expected_label);
        assert!(label.is_ascii());
        assert_eq!(kind.duration_turns(), expected_dur);
    }

    for status in [
        DealStatus::Pending,
        DealStatus::Active,
        DealStatus::Declined,
        DealStatus::Expired,
        DealStatus::Broken {
            violator_seat: 0,
            reason: "attack".to_owned(),
            turn: 2,
        },
    ] {
        assert!(status.tag().is_ascii());
    }
    assert!(PoliticsActionKind::Attack.label().is_ascii());
    assert!(PoliticsActionKind::Target.label().is_ascii());
}

#[test]
fn bounded_deal_goad_and_crown_edge_cases_hold() {
    assert_eq!(
        validate_deal_duration_pure(MIN_DEAL_DURATION_TURNS),
        Ok(MIN_DEAL_DURATION_TURNS)
    );
    assert_eq!(
        validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS),
        Ok(MAX_DEAL_DURATION_TURNS)
    );
    assert_eq!(
        validate_deal_duration_pure(u32::MAX),
        Err(DealBoundsError::InvalidDuration { turns: u32::MAX })
    );

    // Overflow-safe expiration at u32::MAX.
    assert!(is_deal_expired_pure(
        u32::MAX,
        MAX_DEAL_DURATION_TURNS,
        u32::MAX
    ));
    assert!(!is_deal_expired_pure(
        u32::MAX,
        MAX_DEAL_DURATION_TURNS,
        u32::MAX - 1
    ));

    // Out-of-bounds seats on BoundedDealRecord and GoadBinding.
    assert_eq!(
        BoundedDealRecord::new(1, 4, 0, 4, 1, 2),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 4,
            seat_count: 4
        })
    );
    assert_eq!(
        BoundedDealRecord::new(1, 0, 4, 4, 1, 2),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 4,
            seat_count: 4
        })
    );
    assert_eq!(
        validate_goad_cast_pure(4, 0, 4),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 4,
            seat_count: 4
        })
    );
    assert_eq!(
        GoadBinding::new(0, 1, 4, 1, 0),
        Err(DealBoundsError::InvalidDuration { turns: 0 })
    );
    assert!(!is_goaded_attack_legal_pure(1, 0, 1, false));

    // Pure-ASCII error Display formatting.
    for err in [
        DealBoundsError::InvalidDuration { turns: 99 },
        DealBoundsError::SeatOutOfBounds {
            seat: 5,
            seat_count: 4,
        },
        DealBoundsError::SelfGoadDisallowed { seat: 2 },
        DealBoundsError::SelfDealDisallowed { seat: 0 },
    ] {
        assert!(err.to_string().is_ascii());
    }

    // Exclusive crown validation for invalid seat_count bounds.
    assert!(matches!(
        assign_crown_exclusive_pure(0, 0),
        Err(DealBoundsError::SeatOutOfBounds { .. })
    ));
    assert!(matches!(
        assign_crown_exclusive_pure(0, 9),
        Err(DealBoundsError::SeatOutOfBounds { .. })
    ));
    assert!(matches!(
        assign_crown_exclusive_pure(4, 4),
        Err(DealBoundsError::SeatOutOfBounds { .. })
    ));
    assert_eq!(count_crown_holders_pure(0), 0);
    assert_eq!(transfer_crown_on_damage_pure(0b0011, 1, 0, 5, 0), 0);
    assert_eq!(transfer_crown_on_damage_pure(0b0001, 1, 0, 5, 9), 0b0001);
}

#[test]
fn threat_radar_symmetry_life_cap_and_storm_turn_reset() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let initial = hud.threat_radar();
    assert_eq!(initial.seats.len(), 4);
    for (idx, seat) in initial.seats.iter().enumerate() {
        assert_eq!(seat.score_bps, seat.breakdown.total_bps());
        assert_eq!(seat.rank as usize, idx + 1);
        assert_eq!(seat.is_archenemy, initial.archenemy_seat == Some(seat.seat));
    }

    // High life caps cleanly at 2_000 bps.
    hud.update_seat_board(SeatBoardInput {
        seat: 3,
        life: 200,
        total_power: 0,
        open_mana: 0,
        hand_count: 7,
    })
    .unwrap();
    let updated = hud.threat_radar();
    let s3 = updated.seats.iter().find(|s| s.seat == 3).unwrap();
    assert_eq!(s3.breakdown.life_bps, 2_000);
    assert_eq!(s3.score_bps, s3.breakdown.total_bps());
    assert_eq!(updated.archenemy_seat, Some(3));
    assert!(s3.is_archenemy);

    // Storm count resets each turn while crown conservation remains valid.
    hud.trackers_mut().increment_storm();
    hud.trackers_mut().increment_storm();
    assert_eq!(hud.trackers().storm_count, 2);
    let _ = hud.advance_turn();
    assert_eq!(hud.trackers().storm_count, 0);
    assert!(verify_trackers_crown_conservation(hud.trackers(), 4));
}

#[test]
fn showcase_snapshot_and_digests_are_deterministic_and_delimited() {
    let snap_a = showcase_commander_politics_hud();
    let snap_b = showcase_commander_politics_hud();
    assert_eq!(snap_a, snap_b);
    assert_eq!(snap_a.digest, snap_b.digest);
    assert_ne!(snap_a.digest, 0);
    assert_eq!(snap_a.seat_count, 4);
    assert!(snap_a.threat_radar.archenemy_seat.is_some());
    assert!(verify_trackers_crown_conservation(&snap_a.trackers, 4));

    let json_a = serde_json::to_string(&snap_a).unwrap();
    let json_b = serde_json::to_string(&snap_b).unwrap();
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());

    let snap_rt: PoliticsHudSnapshot = serde_json::from_str(&json_a).unwrap();
    assert_eq!(snap_rt, snap_a);
    let radar_json = serde_json::to_string(&snap_a.threat_radar).unwrap();
    let radar_rt: TableThreatRadar = serde_json::from_str(&radar_json).unwrap();
    assert_eq!(radar_rt, snap_a.threat_radar);

    // hash_digest separates adjacent string boundaries with 0xff delimiter.
    let h1 = hash_digest(&["ab".to_owned(), "c".to_owned()]);
    let h2 = hash_digest(&["a".to_owned(), "bc".to_owned()]);
    assert_ne!(h1, h2);

    // compute_politics_bounds_digest changes on deal/goad/crown mutations.
    let deal = BoundedDealRecord::new(1, 0, 1, 4, 1, 2).unwrap();
    let goad = GoadBinding::new(2, 3, 4, 1, 2).unwrap();
    let d_empty = compute_politics_bounds_digest(&[], &[], 0, 0);
    let d_deal = compute_politics_bounds_digest(&[deal], &[], 0, 0);
    let d_both = compute_politics_bounds_digest(&[deal], &[goad], 1, 4);
    assert_eq!(
        d_both,
        compute_politics_bounds_digest(&[deal], &[goad], 1, 4)
    );
    assert_ne!(d_empty, d_deal);
    assert_ne!(d_deal, d_both);
}
