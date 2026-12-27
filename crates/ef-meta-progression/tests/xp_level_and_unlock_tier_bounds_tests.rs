use ef_meta_progression::{
    BASE_XP_PER_LEVEL, DEFAULT_MAX_PROGRESSION_LEVEL, HARD_MAX_PROGRESSION_LEVEL, MAX_ASCENSION,
    MAX_ASCENSION_BOUND, MAX_SINGLE_XP_AWARD, MIN_PROGRESSION_LEVEL, UNLOCK_TIER_COUNT,
    XpBoundError, award_xp_bounded_pure, checked_add_xp_pure, claim_unlock_tier_idempotent_pure,
    clamp_max_progression_level_pure, cumulative_xp_for_level_pure, level_for_xp_pure,
};

#[test]
fn level_curve_and_xp_accumulation_stay_monotonic_and_clamped() {
    assert_eq!(MAX_ASCENSION_BOUND, MAX_ASCENSION);
    assert_eq!(clamp_max_progression_level_pure(0), MIN_PROGRESSION_LEVEL);
    assert_eq!(
        clamp_max_progression_level_pure(9_999),
        HARD_MAX_PROGRESSION_LEVEL
    );
    assert_eq!(cumulative_xp_for_level_pure(1, 100), 0);
    assert_eq!(cumulative_xp_for_level_pure(2, 100), BASE_XP_PER_LEVEL);
    assert_eq!(cumulative_xp_for_level_pure(3, 100), 3 * BASE_XP_PER_LEVEL);

    assert_eq!(level_for_xp_pure(0, DEFAULT_MAX_PROGRESSION_LEVEL), 1);
    assert_eq!(
        level_for_xp_pure(BASE_XP_PER_LEVEL, DEFAULT_MAX_PROGRESSION_LEVEL),
        2
    );
    assert_eq!(
        level_for_xp_pure(u64::MAX, DEFAULT_MAX_PROGRESSION_LEVEL),
        DEFAULT_MAX_PROGRESSION_LEVEL
    );

    let step = award_xp_bounded_pure(0, MAX_SINGLE_XP_AWARD + 500, DEFAULT_MAX_PROGRESSION_LEVEL);
    assert_eq!(step.total_xp, MAX_SINGLE_XP_AWARD);
    assert!(step.level >= 2);
    assert!(step.level <= DEFAULT_MAX_PROGRESSION_LEVEL);

    let capped = award_xp_bounded_pure(u64::MAX - 5, 100, DEFAULT_MAX_PROGRESSION_LEVEL);
    assert_eq!(capped.total_xp, u64::MAX);
    assert_eq!(capped.level, DEFAULT_MAX_PROGRESSION_LEVEL);
}

#[test]
fn checked_add_xp_rejects_overflow_and_ceiling_breach() {
    assert_eq!(checked_add_xp_pure(500, 250, 1_000), Some(750));
    assert_eq!(checked_add_xp_pure(500, 501, 1_000), None);
    assert_eq!(checked_add_xp_pure(u64::MAX - 3, 4, u64::MAX), None);
}

#[test]
fn unlock_tier_claim_bitmask_is_idempotent_and_fails_closed() {
    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, UNLOCK_TIER_COUNT, 100, 1),
        Err(XpBoundError::TierIndexOutOfRange {
            tier_index: UNLOCK_TIER_COUNT,
        })
    );
    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, 3, 4, 5),
        Err(XpBoundError::TierLevelRequirementNotMet {
            current_level: 4,
            required_level: 5,
        })
    );

    let first = claim_unlock_tier_idempotent_pure(0, 3, 5, 5).expect("eligible first claim");
    assert!(first.newly_claimed);
    assert_eq!(first.next_mask, 1_u32 << 3);

    let second =
        claim_unlock_tier_idempotent_pure(first.next_mask, 3, 5, 5).expect("idempotent re-claim");
    assert!(!second.newly_claimed);
    assert_eq!(second.next_mask, first.next_mask);
}
