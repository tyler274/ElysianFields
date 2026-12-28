use ef_raccoon_betrayal_director::betrayal_bounty_and_truce_timer_bounds::{
    BETRAYAL_BOUNTY_KANI_HARNESS_COUNT, BetrayalBoundsError, MAX_RAID_SEATS,
    MAX_TRUCE_COOLDOWN_TURNS, split_bounty_pool_exact_pure, split_bounty_shares_vec,
    tick_truce_cooldown_pure, validate_betrayal_target_pure, validate_truce_protection_pure,
};

#[test]
fn bounty_pool_split_conserves_exact_total_with_zero_mint_or_loss() {
    assert_eq!(BETRAYAL_BOUNTY_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        split_bounty_pool_exact_pure(100, 0),
        Err(BetrayalBoundsError::InvalidRecipientCount { count: 0 })
    );
    assert_eq!(
        split_bounty_pool_exact_pure(100, MAX_RAID_SEATS + 1),
        Err(BetrayalBoundsError::InvalidRecipientCount {
            count: MAX_RAID_SEATS + 1,
        })
    );

    let split = split_bounty_pool_exact_pure(100, 3).expect("valid split");
    assert_eq!(split.per_recipient, 33);
    assert_eq!(split.remainder, 1);
    assert_eq!(split.accounted_total(), 100);

    let (payouts, remainder) = split_bounty_shares_vec(u64::MAX, 4).expect("max pool split");
    assert_eq!(payouts.len(), 4);
    let total: u128 = payouts.iter().map(|&v| v as u128).sum::<u128>() + (remainder as u128);
    assert_eq!(total, u64::MAX as u128);
}

#[test]
fn truce_countdown_and_self_betrayal_guards_fail_closed() {
    assert_eq!(
        tick_truce_cooldown_pure(20, 0, MAX_TRUCE_COOLDOWN_TURNS),
        12
    );
    assert_eq!(tick_truce_cooldown_pure(5, 2, MAX_TRUCE_COOLDOWN_TURNS), 3);
    assert_eq!(tick_truce_cooldown_pure(3, 10, MAX_TRUCE_COOLDOWN_TURNS), 0);

    assert_eq!(
        validate_truce_protection_pure(0),
        Err(BetrayalBoundsError::TruceExpired)
    );
    assert!(validate_truce_protection_pure(1).is_ok());

    assert_eq!(
        validate_betrayal_target_pure(1, 1, 4, 0),
        Err(BetrayalBoundsError::SelfBetrayalForbidden { seat: 1 })
    );
    assert_eq!(
        validate_betrayal_target_pure(0, 2, 4, 2),
        Err(BetrayalBoundsError::TruceStillActive { remaining_turns: 2 })
    );
    assert_eq!(
        validate_betrayal_target_pure(4, 1, 4, 0),
        Err(BetrayalBoundsError::InvalidSeat { seat: 4 })
    );
    assert!(validate_betrayal_target_pure(0, 2, 4, 0).is_ok());
}
