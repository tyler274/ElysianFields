use ef_commander_politics_hud::{
    BoundedDealRecord, DealBoundsError, GoadBinding, MAX_DEAL_DURATION_TURNS, SpecialTrackersState,
    assign_crown_exclusive_pure, clear_expired_goads, compute_politics_bounds_digest,
    count_crown_holders_pure, is_goaded_attack_legal_pure, purge_expired_deals,
    transfer_crown_on_damage_pure, validate_deal_duration_pure, validate_goad_cast_pure,
    verify_trackers_crown_conservation,
};

#[test]
fn bounded_deals_validate_duration_and_purge_on_expiry() {
    assert_eq!(
        validate_deal_duration_pure(0),
        Err(DealBoundsError::InvalidDuration { turns: 0 })
    );
    assert_eq!(
        validate_deal_duration_pure(MAX_DEAL_DURATION_TURNS + 1),
        Err(DealBoundsError::InvalidDuration {
            turns: MAX_DEAL_DURATION_TURNS + 1
        })
    );
    assert_eq!(
        BoundedDealRecord::new(1, 0, 0, 4, 1, 2),
        Err(DealBoundsError::SelfDealDisallowed { seat: 0 })
    );

    let mut deals = vec![
        BoundedDealRecord::new(1, 0, 1, 4, 1, 2).expect("valid deal 1"),
        BoundedDealRecord::new(2, 2, 3, 4, 2, 4).expect("valid deal 2"),
    ];
    assert_eq!(purge_expired_deals(&mut deals, 2), 0);
    assert_eq!(purge_expired_deals(&mut deals, 3), 1);
    assert_eq!(deals.len(), 1);
    assert_eq!(deals[0].deal_id, 2);
}

#[test]
fn goad_rules_block_self_goad_enforce_targets_and_clear_expired() {
    assert_eq!(
        validate_goad_cast_pure(2, 2, 4),
        Err(DealBoundsError::SelfGoadDisallowed { seat: 2 })
    );
    assert!(!is_goaded_attack_legal_pure(1, 0, 0, true));
    assert!(is_goaded_attack_legal_pure(1, 0, 2, true));
    assert!(is_goaded_attack_legal_pure(1, 0, 0, false));
    assert!(!is_goaded_attack_legal_pure(1, 0, 1, true));

    let mut goads = vec![
        GoadBinding::new(0, 1, 4, 1, 1).expect("valid goad 1"),
        GoadBinding::new(2, 3, 4, 1, 3).expect("valid goad 2"),
    ];
    assert_eq!(clear_expired_goads(&mut goads, 2), 1);
    assert_eq!(goads.len(), 1);
    assert_eq!(goads[0].goader_seat, 2);
}

#[test]
fn monarch_and_initiative_conserve_at_most_one_holder() {
    let m0 = assign_crown_exclusive_pure(0, 4).expect("seat 0 valid");
    assert_eq!(count_crown_holders_pure(m0), 1);

    // Zero damage does not transfer crown.
    assert_eq!(transfer_crown_on_damage_pure(m0, 2, 0, 0, 4), m0);
    // Unblocked hit on holder transfers crown exclusively to attacker.
    let m2 = transfer_crown_on_damage_pure(m0, 2, 0, 4, 4);
    assert_eq!(m2, 1_u8 << 2);
    assert_eq!(count_crown_holders_pure(m2), 1);
    // Corrupted multi-holder input fails closed to 0.
    assert_eq!(transfer_crown_on_damage_pure(0b0011, 2, 0, 5, 4), 0);

    let mut trackers = SpecialTrackersState::new(4);
    let _ = trackers.set_monarch(1);
    let _ = trackers.take_initiative(3);
    assert!(verify_trackers_crown_conservation(&trackers, 4));

    let d1 = compute_politics_bounds_digest(&[], &[], m0, 0);
    let d2 = compute_politics_bounds_digest(&[], &[], m2, 0);
    assert_ne!(d1, d2);
}
