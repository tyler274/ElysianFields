//! G143.37 QA suite for `ef-raccoon-betrayal-director`.
//!
//! Covers truce cooldown clamping, betrayal target validation, exact integer
//! bounty-pool split conservation, zero-leak redaction showcase invariants, and
//! deterministic digest parity.

#![forbid(unsafe_code)]

use ef_raccoon_betrayal_director::{
    BetrayalBoundsError, MAX_RAID_SEATS, MAX_TRUCE_COOLDOWN_TURNS, clamp_truce_turns_pure,
    run_raccoon_betrayal_director_showcase, split_bounty_pool_exact_pure, split_bounty_shares_vec,
    tick_truce_cooldown_pure, validate_betrayal_target_pure, validate_truce_protection_pure,
};

#[test]
fn truce_cooldown_betrayal_target_and_exact_bounty_split_conservation() {
    assert_eq!(clamp_truce_turns_pure(0, MAX_TRUCE_COOLDOWN_TURNS), 0);
    assert_eq!(
        clamp_truce_turns_pure(u8::MAX, u8::MAX),
        MAX_TRUCE_COOLDOWN_TURNS
    );
    assert_eq!(tick_truce_cooldown_pure(0, 1, MAX_TRUCE_COOLDOWN_TURNS), 0);
    assert_eq!(tick_truce_cooldown_pure(3, 1, MAX_TRUCE_COOLDOWN_TURNS), 2);

    assert_eq!(
        validate_truce_protection_pure(0),
        Err(BetrayalBoundsError::TruceExpired)
    );
    assert_eq!(validate_truce_protection_pure(2), Ok(()));

    assert_eq!(
        validate_betrayal_target_pure(0, 1, MAX_RAID_SEATS, 0),
        Ok(())
    );
    assert_eq!(
        validate_betrayal_target_pure(0, 1, MAX_RAID_SEATS, 2),
        Err(BetrayalBoundsError::TruceStillActive { remaining_turns: 2 })
    );
    assert_eq!(
        validate_betrayal_target_pure(1, 1, MAX_RAID_SEATS, 0),
        Err(BetrayalBoundsError::SelfBetrayalForbidden { seat: 1 })
    );
    assert_eq!(
        validate_betrayal_target_pure(0, MAX_RAID_SEATS, MAX_RAID_SEATS, 0),
        Err(BetrayalBoundsError::InvalidSeat {
            seat: MAX_RAID_SEATS
        })
    );

    // Exact split preserves total pool == sum(shares) + remainder.
    let split = split_bounty_pool_exact_pure(100, 3).expect("valid split");
    assert_eq!(split.per_recipient, 33);
    assert_eq!(split.remainder, 1);
    assert_eq!(split.accounted_total(), 100);

    let (payouts, remainder) = split_bounty_shares_vec(100, 3).expect("vec split");
    assert_eq!(payouts.iter().copied().sum::<u64>() + remainder, 100);
    assert_eq!(
        split_bounty_pool_exact_pure(100, 0),
        Err(BetrayalBoundsError::InvalidRecipientCount { count: 0 })
    );
}

#[test]
fn director_showcase_redaction_zero_leak_and_determinism() {
    let show_a = run_raccoon_betrayal_director_showcase();
    let show_b = run_raccoon_betrayal_director_showcase();
    assert_eq!(show_a.fnv1a_digest, show_b.fnv1a_digest);
    assert_eq!(show_a.sample_redaction_violations, 0);
    assert!(show_a.sample_conservation_verified);
    assert!(show_a.all_invariants_passed);
}
