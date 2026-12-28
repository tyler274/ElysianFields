#![forbid(unsafe_code)]

use ef_meta_progression::{
    HARD_MAX_PROGRESSION_LEVEL, LadderRating, MAX_ASCENSION, MAX_MMR, MAX_RD, MIN_MMR,
    MIN_PROGRESSION_LEVEL, MIN_RD, MetaProfile, MetaProgressionError, RankTier, SaveEnvelope,
    UNLOCK_TIER_COUNT, XpBoundError, award_xp_bounded_pure, calculate_mythic_percentage,
    calculate_mythic_percentage_in_cohort, checked_add_xp_pure, claim_unlock_tier_idempotent_pure,
    decode_and_verify_meta_save, encode_meta_save, expected_win_bps, record_match_result,
};

#[test]
fn v2_save_decode_clamps_tampered_ladder_fields_and_rejects_bad_digest() {
    let mut profile = MetaProfile::new("g144-player");
    profile.ladder = LadderRating {
        mmr: i32::MAX,
        rd: 0,
        wins: 10,
        losses: 2,
        tier: RankTier::Mythic,
        division: 4,
        pips: 99,
    };
    let encoded = encode_meta_save(&profile).expect("encode");
    let decoded = decode_and_verify_meta_save(&encoded).expect("decode");
    assert_eq!(decoded.ladder.mmr, MAX_MMR);
    assert_eq!(decoded.ladder.rd, MIN_RD);
    assert_eq!(decoded.ladder.division, RankTier::HIGHEST_DIVISION);
    assert_eq!(decoded.ladder.pips, RankTier::PIPS_PER_DIVISION - 1);

    let mut gold_profile = MetaProfile::new("g144-gold");
    gold_profile.ladder.tier = RankTier::Gold;
    gold_profile.ladder.mmr = i32::MIN;
    gold_profile.ladder.rd = u32::MAX;
    gold_profile.ladder.division = 0;
    let gold_decoded =
        decode_and_verify_meta_save(&encode_meta_save(&gold_profile).expect("encode"))
            .expect("decode");
    assert_eq!(gold_decoded.ladder.mmr, MIN_MMR);
    assert_eq!(gold_decoded.ladder.rd, MAX_RD);
    assert_eq!(gold_decoded.ladder.division, RankTier::HIGHEST_DIVISION);

    let tampered = SaveEnvelope {
        digest: encoded.digest ^ 1,
        ..encoded
    };
    assert!(matches!(
        decode_and_verify_meta_save(&tampered),
        Err(MetaProgressionError::SaveDigestMismatch { .. })
    ));
}

#[test]
fn xp_level_unlock_tiers_and_ladder_math_stay_bounded() {
    assert_eq!(checked_add_xp_pure(u64::MAX, 1, u64::MAX), None);
    let max_state = award_xp_bounded_pure(u64::MAX, u64::MAX, u16::MAX);
    assert_eq!(max_state.total_xp, u64::MAX);
    assert_eq!(max_state.max_level, HARD_MAX_PROGRESSION_LEVEL);
    assert_eq!(max_state.level, HARD_MAX_PROGRESSION_LEVEL);

    let min_state = award_xp_bounded_pure(0, 0, 0);
    assert_eq!(min_state.max_level, MIN_PROGRESSION_LEVEL);
    assert_eq!(min_state.level, MIN_PROGRESSION_LEVEL);

    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, UNLOCK_TIER_COUNT, 100, 1),
        Err(XpBoundError::TierIndexOutOfRange {
            tier_index: UNLOCK_TIER_COUNT,
        })
    );
    let first = claim_unlock_tier_idempotent_pure(0, 3, 10, 5).expect("claim ok");
    assert!(first.newly_claimed);
    let second = claim_unlock_tier_idempotent_pure(first.next_mask, 3, 10, 5).expect("idempotent");
    assert!(!second.newly_claimed);
    assert_eq!(first.next_mask, second.next_mask);

    assert_eq!(expected_win_bps(0), 5_000);
    assert_eq!(expected_win_bps(i32::MIN), 50);
    assert_eq!(expected_win_bps(i32::MAX), 9_950);
    assert_eq!(calculate_mythic_percentage(i32::MIN), 1);
    assert_eq!(calculate_mythic_percentage(i32::MAX), 100);
    assert_eq!(
        calculate_mythic_percentage_in_cohort(1500, &[]),
        calculate_mythic_percentage(1500)
    );

    let mut rating = LadderRating::at_tier_floor(RankTier::Bronze, MIN_MMR, MIN_RD);
    let _ = record_match_result(&mut rating, MAX_MMR, false);
    assert!((MIN_MMR..=MAX_MMR).contains(&rating.mmr));
    assert!(rating.losses == 1);

    let mut profile = MetaProfile::new("g144-shards");
    profile.shards = u32::MAX;
    profile.grant_shards(100);
    assert_eq!(profile.shards, u32::MAX);
    assert!(profile.grant_ascension_clear_rewards(u8::MAX).cleared_level == MAX_ASCENSION);
}
