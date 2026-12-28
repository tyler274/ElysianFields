//! G146 E2E coverage for `ef-raccoon-betrayal-director`: exact bounty pool
//! conservation across recipients and truce cooldown clamping.

#![forbid(unsafe_code)]

use ef_raccoon_betrayal_director::{
    BetrayalBoundsError, MAX_RAID_SEATS, MAX_TRUCE_COOLDOWN_TURNS, clamp_truce_turns_pure,
    split_bounty_pool_exact_pure,
};

#[test]
fn betrayal_bounty_split_conserves_exact_total_and_truce_clamps() {
    assert!(matches!(
        split_bounty_pool_exact_pure(1_000, 0),
        Err(BetrayalBoundsError::InvalidRecipientCount { count: 0 })
    ));
    assert!(matches!(
        split_bounty_pool_exact_pure(1_000, MAX_RAID_SEATS + 1),
        Err(BetrayalBoundsError::InvalidRecipientCount { .. })
    ));
    for pool in [0_u64, 1, 7, 1_000_003, u64::MAX] {
        for count in 1..=MAX_RAID_SEATS {
            let split = split_bounty_pool_exact_pure(pool, count).expect("valid split");
            assert_eq!(split.accounted_total(), u128::from(pool));
            assert!(split.remainder < u64::from(count));
        }
    }
    assert_eq!(
        clamp_truce_turns_pure(u8::MAX, u8::MAX),
        MAX_TRUCE_COOLDOWN_TURNS
    );
}
