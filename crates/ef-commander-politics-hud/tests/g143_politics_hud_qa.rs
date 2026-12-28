#![forbid(unsafe_code)]

use ef_commander_politics_hud::{
    BoundedDealRecord, COMMANDER_DANGER_THRESHOLD, COMMANDER_LETHAL_THRESHOLD,
    CommanderDamageAlertKind, CommanderDamageBoard, DealBoundsError, GoadBinding,
    MAX_DEAL_DURATION_TURNS, MIN_DEAL_DURATION_TURNS, PoliticsHudController, PoliticsHudError,
    SpecialTrackersState, assign_crown_exclusive_pure, clear_expired_goads,
    compute_politics_bounds_digest, count_crown_holders_pure, is_deal_expired_pure,
    is_goaded_attack_legal_pure, purge_expired_deals, transfer_crown_on_damage_pure,
    validate_deal_duration_pure, validate_goad_cast_pure, verify_trackers_crown_conservation,
};

#[test]
fn g143_deal_duration_expiry_and_goad_validation_bounds() {
    assert_eq!(
        validate_deal_duration_pure(0),
        Err(DealBoundsError::InvalidDuration { turns: 0 })
    );
    assert_eq!(
        validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS + 1),
        Err(DealBoundsError::InvalidDuration {
            turns: MAX_DEAL_DURATION_TURNS + 1,
        })
    );
    assert_eq!(
        validate_deal_duration_pure(MIN_DEAL_DURATION_TURNS),
        Ok(MIN_DEAL_DURATION_TURNS)
    );
    assert!(!is_deal_expired_pure(u32::MAX - 1, 5, u32::MAX - 1));
    assert!(is_deal_expired_pure(u32::MAX - 1, 5, u32::MAX));

    assert_eq!(
        BoundedDealRecord::new(1, 0, 0, 4, 1, 2),
        Err(DealBoundsError::SelfDealDisallowed { seat: 0 })
    );
    assert_eq!(
        BoundedDealRecord::new(1, 4, 1, 4, 1, 2),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 4,
            seat_count: 4,
        })
    );
    assert_eq!(
        validate_goad_cast_pure(2, 2, 4),
        Err(DealBoundsError::SelfGoadDisallowed { seat: 2 })
    );
    assert!(!is_goaded_attack_legal_pure(1, 0, 1, true));
    assert!(!is_goaded_attack_legal_pure(1, 0, 0, true));
    assert!(is_goaded_attack_legal_pure(1, 0, 2, true));
    assert!(is_goaded_attack_legal_pure(1, 0, 0, false));

    let mut deals = vec![
        BoundedDealRecord::new(10, 0, 1, 4, 1, 2).expect("deal 1"),
        BoundedDealRecord::new(11, 2, 3, 4, 2, 4).expect("deal 2"),
    ];
    let mut goads = vec![GoadBinding::new(0, 1, 4, 1, 2).expect("goad 1")];
    let d1 = compute_politics_bounds_digest(&deals, &goads, 0b0001, 0b0010);
    let d2 = compute_politics_bounds_digest(&deals, &goads, 0b0001, 0b0010);
    assert_eq!(d1, d2);

    assert_eq!(purge_expired_deals(&mut deals, 3), 1);
    assert_eq!(deals.len(), 1);
    assert_eq!(clear_expired_goads(&mut goads, 3), 1);
    assert!(goads.is_empty());
}

#[test]
fn g143_crown_single_holder_conservation_and_fail_closed_mask() {
    assert_eq!(
        assign_crown_exclusive_pure(4, 4),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 4,
            seat_count: 4,
        })
    );
    assert_eq!(
        assign_crown_exclusive_pure(0, 0),
        Err(DealBoundsError::SeatOutOfBounds {
            seat: 0,
            seat_count: 0,
        })
    );

    let mask = assign_crown_exclusive_pure(2, 4).expect("assign seat 2");
    assert_eq!(count_crown_holders_pure(mask), 1);

    // Zero damage does not transfer crown.
    assert_eq!(transfer_crown_on_damage_pure(mask, 1, 2, 0, 4), mask);
    // Damage to non-holder does not transfer crown.
    assert_eq!(transfer_crown_on_damage_pure(mask, 1, 0, 5, 4), mask);
    // Positive damage to holder transfers exclusively to attacker.
    let next = transfer_crown_on_damage_pure(mask, 1, 2, 3, 4);
    assert_eq!(next, 0b0010);
    assert_eq!(count_crown_holders_pure(next), 1);
    // Corrupted multi-holder mask fails closed to zero.
    assert_eq!(transfer_crown_on_damage_pure(0b0101, 1, 2, 5, 4), 0);

    let mut trackers = SpecialTrackersState::new(4);
    trackers.monarch = Some(2);
    trackers.initiative = Some(0);
    assert!(verify_trackers_crown_conservation(&trackers, 4));
    trackers.monarch = Some(4);
    assert!(!verify_trackers_crown_conservation(&trackers, 4));
}

#[test]
fn g143_partner_commander_damage_isolation_and_pod_bounds() {
    assert!(matches!(
        PoliticsHudController::new(1),
        Err(PoliticsHudError::InvalidSeatCount { seat_count: 1 })
    ));
    assert!(matches!(
        PoliticsHudController::new(9),
        Err(PoliticsHudError::InvalidSeatCount { seat_count: 9 })
    ));

    let mut board = CommanderDamageBoard::new(4);
    // CR 903.10a: Partner slots 0 and 1 never pool combat damage.
    let alerts0 = board
        .record_damage(0, 0, 1, COMMANDER_DANGER_THRESHOLD - 1)
        .expect("slot 0 dmg");
    let alerts1 = board
        .record_damage(0, 1, 1, COMMANDER_DANGER_THRESHOLD - 1)
        .expect("slot 1 dmg");
    assert!(alerts0.is_empty());
    assert!(alerts1.is_empty());

    // Jumping directly past lethal emits LethalCommanderDamage once (not DangerAlert).
    let lethal = board
        .record_damage(0, 0, 1, COMMANDER_LETHAL_THRESHOLD)
        .expect("lethal dmg");
    assert_eq!(lethal.len(), 1);
    assert_eq!(
        lethal[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );

    assert!(matches!(
        board.record_damage(0, 2, 1, 1),
        Err(PoliticsHudError::InvalidCommanderSlot { slot: 2 })
    ));

    let pod = PoliticsHudController::new_commander_pod();
    assert_eq!(pod.seat_count(), 4);
    assert_eq!(pod.current_turn(), 1);
}
