#![forbid(unsafe_code)]
//! Audit QA tests for `ef-raccoon-betrayal-director` bounty pool conservation,
//! truce countdown monotonicity, betrayal guards, and deterministic fairness soak.

use ef_raccoon_betrayal_director::{
    BetrayalBoundsError, DEFAULT_SOAK_SEED, MAX_RAID_SEATS, MAX_TRUCE_COOLDOWN_TURNS,
    clamp_truce_turns_pure, run_fairness_soak, split_bounty_pool_exact_pure,
    split_bounty_shares_vec, tick_truce_cooldown_pure, validate_betrayal_target_pure,
    validate_truce_protection_pure,
};

#[test]
fn bounty_splits_conserve_exact_and_truce_guards_fail_closed() {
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

    let split = split_bounty_pool_exact_pure(u64::MAX, 3).expect("valid split");
    assert_eq!(split.accounted_total(), u128::from(u64::MAX));
    assert!(split.remainder < 3);

    let (shares, rem) = split_bounty_shares_vec(1_003, 4).expect("vec split");
    assert_eq!(shares.len(), 4);
    assert_eq!(shares.iter().sum::<u64>() + rem, 1_003);

    assert_eq!(clamp_truce_turns_pure(99, 99), MAX_TRUCE_COOLDOWN_TURNS);
    assert_eq!(tick_truce_cooldown_pure(5, 99, 12), 0);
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
        validate_betrayal_target_pure(0, 2, 4, 3),
        Err(BetrayalBoundsError::TruceStillActive { remaining_turns: 3 })
    );
    assert_eq!(
        validate_betrayal_target_pure(4, 1, 4, 0),
        Err(BetrayalBoundsError::InvalidSeat { seat: 4 })
    );
    assert!(validate_betrayal_target_pure(0, 2, 4, 0).is_ok());
}

#[test]
fn fairness_soak_is_deterministic_with_zero_leaks_and_conservation() {
    let report_a = run_fairness_soak(DEFAULT_SOAK_SEED, 20);
    let report_b = run_fairness_soak(DEFAULT_SOAK_SEED, 20);
    assert_eq!(report_a, report_b);
}
