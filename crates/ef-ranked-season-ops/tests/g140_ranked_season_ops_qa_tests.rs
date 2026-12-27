#![forbid(unsafe_code)]
//! Integration QA tests for `ef-ranked-season-ops`.

use ef_meta_progression::{MAX_RD, MetaProfile, RankTier};
use ef_ranked_season_ops::{
    ALL_RANK_TIERS, DECAY_POINTS_PER_DAY, GRACE_INACTIVE_DAYS, MAX_INACTIVE_DAYS_CAP,
    MAX_RATING_CEIL, MAX_SEASON_REWARD_COINS, MAX_TIER_ORDINAL, MIN_RATING_FLOOR,
    MIN_VOLATILITY_BPS, RankedOpsError, RankedSeasonOpsReport, RatingConfig, RewardClaimError,
    SeasonResetConfig, SeasonRewardClaimLedger, SeasonStanding, apply_season_rating_decay_pure,
    claim_season_rewards, g_factor_bps, isqrt_u64, reward_for_tier, run_ranked_season_ops_showcase,
    run_ranked_season_ops_showcase_json, soft_reset_tier, soft_season_reset, tier_reward_cap_pure,
    try_claim_tier_reward_mask_pure, zero_sum_commander_delta,
};

#[test]
fn season_rollover_mmr_decay_bounds_and_invalid_transitions() {
    // Extreme clamping on rating, floor, and inactive days.
    let lo = apply_season_rating_decay_pure(0, 0, 0);
    assert_eq!(lo.rating_before, MIN_RATING_FLOOR);
    assert_eq!(lo.floor_used, MIN_RATING_FLOOR);
    assert_eq!(lo.rating_after, MIN_RATING_FLOOR);
    assert_eq!(lo.decay_applied, 0);

    let hi = apply_season_rating_decay_pure(u32::MAX, 1_500, u16::MAX);
    assert_eq!(hi.rating_before, MAX_RATING_CEIL);
    assert_eq!(hi.effective_inactive_days, MAX_INACTIVE_DAYS_CAP);
    let expected_decay =
        u32::from(MAX_INACTIVE_DAYS_CAP - GRACE_INACTIVE_DAYS) * DECAY_POINTS_PER_DAY;
    assert_eq!(hi.decay_applied, expected_decay);
    assert_eq!(hi.rating_after + hi.decay_applied, hi.rating_before);

    // Monotonic non-increasing in inactive_days across grace boundary.
    let day_samples = [
        0_u16,
        GRACE_INACTIVE_DAYS,
        GRACE_INACTIVE_DAYS + 1,
        20,
        50,
        MAX_INACTIVE_DAYS_CAP,
        u16::MAX,
    ];
    let mut prev_rating = u32::MAX;
    for days in day_samples {
        let out = apply_season_rating_decay_pure(2_400, 1_200, days);
        assert!(out.rating_after <= prev_rating);
        assert!(out.rating_after >= out.floor_used);
        assert_eq!(out.rating_after + out.decay_applied, out.rating_before);
        prev_rating = out.rating_after;
    }

    // Soft season reset compresses both above- and below-anchor ratings toward anchor.
    let rating_cfg = RatingConfig::default();
    let reset_cfg = SeasonResetConfig {
        anchor_mmr: 1_500,
        retention_bps: 5_000,
        rd_boost: 80,
    };
    let mut high = SeasonStanding::seeded("stelle-hi", 1, RankTier::Diamond, 2_100, 100);
    high.matches_this_season = 12;
    high.demotion_protection_matches = 2;
    high.commander_placements = [4, 3, 2, 1];
    let _ = high.claimed_reward_tiers.insert(RankTier::Diamond);

    let hi_receipt =
        soft_season_reset(&mut high, 2, &reset_cfg, &rating_cfg).expect("high reset succeeds");
    assert_eq!(hi_receipt.old_mmr, 2_100);
    assert_eq!(hi_receipt.new_mmr, 1_800);
    assert_eq!(hi_receipt.new_rd, 180);
    assert_eq!(hi_receipt.new_tier, RankTier::Gold);
    assert_eq!(high.matches_this_season, 0);
    assert_eq!(high.demotion_protection_matches, 0);
    assert_eq!(high.commander_placements, [0; 4]);
    assert!(high.claimed_reward_tiers.is_empty());

    let mut low = SeasonStanding::seeded("stelle-lo", 1, RankTier::Silver, 1_100, MAX_RD);
    let lo_receipt =
        soft_season_reset(&mut low, 2, &reset_cfg, &rating_cfg).expect("low reset succeeds");
    assert_eq!(lo_receipt.new_mmr, 1_300);
    assert_eq!(lo_receipt.new_rd, MAX_RD);

    // Retention bps outside 0..=10_000 clamps cleanly.
    let mut clamped = SeasonStanding::seeded("stelle-clamp", 1, RankTier::Mythic, 2_000, 80);
    let over_reset = SeasonResetConfig {
        anchor_mmr: 1_500,
        retention_bps: 25_000,
        rd_boost: 0,
    };
    let over_receipt =
        soft_season_reset(&mut clamped, 2, &over_reset, &rating_cfg).expect("clamped reset");
    assert_eq!(over_receipt.new_mmr, 2_000);

    // Reject same or backwards season transition.
    let bad_season = soft_season_reset(&mut high, 2, &reset_cfg, &rating_cfg);
    assert!(matches!(
        bad_season,
        Err(RankedOpsError::InvalidSeasonTransition {
            current: 2,
            target: 2,
        })
    ));
    assert!(bad_season.expect_err("err").to_string().is_ascii());

    // RatingConfig validation rejects malformed bounds.
    let base = RatingConfig::default();
    for bad in [
        RatingConfig {
            rating_floor: base.rating_ceiling,
            ..base.clone()
        },
        RatingConfig {
            min_rd: 0,
            ..base.clone()
        },
        RatingConfig {
            min_rd: base.max_rd + 1,
            ..base.clone()
        },
        RatingConfig {
            min_volatility_bps: 0,
            ..base.clone()
        },
        RatingConfig {
            min_volatility_bps: MIN_VOLATILITY_BPS + 2_000,
            ..base.clone()
        },
        RatingConfig {
            k_base: 0,
            ..base.clone()
        },
        RatingConfig {
            k_rd_bonus: -1,
            ..base
        },
    ] {
        let err = bad.validate().expect_err("invalid config rejected");
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn rank_tier_monotonicity_commander_zero_sum_and_reward_conservation() {
    // soft_reset_tier is monotone non-decreasing and never promotes above current tier.
    let mut prev_reset = RankTier::Bronze;
    let mut prev_shards = 0_u32;
    let mut prev_packs = 0_u32;
    for tier in ALL_RANK_TIERS {
        let (reset_tier, _) = soft_reset_tier(tier);
        assert!(reset_tier <= tier);
        assert!(reset_tier >= prev_reset);
        prev_reset = reset_tier;

        let grant = reward_for_tier(tier);
        assert!(grant.shards > prev_shards);
        assert!(grant.booster_packs > prev_packs);
        prev_shards = grant.shards;
        prev_packs = grant.booster_packs;
    }

    // Pure reward cap monotonicity and cumulative conservation.
    let mut prev_cap = 0_u64;
    let mut total_cap = 0_u64;
    for ord in 0..=MAX_TIER_ORDINAL {
        let cap = tier_reward_cap_pure(ord);
        assert!(cap > prev_cap);
        prev_cap = cap;
        total_cap += cap;
    }
    assert!(total_cap <= MAX_SEASON_REWARD_COINS);
    assert_eq!(tier_reward_cap_pure(MAX_TIER_ORDINAL + 1), 0);

    // Pure mask transition leaves state untouched on rejection.
    assert_eq!(try_claim_tier_reward_mask_pure(0, 2, 3), (0, 0, false));
    assert_eq!(
        try_claim_tier_reward_mask_pure(0b10, 2, 1),
        (0b10, 0, false)
    );
    assert_eq!(try_claim_tier_reward_mask_pure(0, 5, 6), (0, 0, false));
    assert_eq!(
        SeasonRewardClaimLedger::new(u8::MAX).highest_achieved_tier,
        MAX_TIER_ORDINAL
    );
    assert!(
        RewardClaimError::AlreadyClaimed { tier: 0 }
            .to_string()
            .is_ascii()
    );

    // Stateful claim_season_rewards credits Bronze..=peak_tier and is idempotent.
    let mut standing = SeasonStanding::seeded("stelle", 1, RankTier::Gold, 1_550, 100);
    let mut meta = MetaProfile::with_starting_shards("stelle", 0);
    let expected_shards = reward_for_tier(RankTier::Bronze).shards
        + reward_for_tier(RankTier::Silver).shards
        + reward_for_tier(RankTier::Gold).shards;
    let expected_packs = reward_for_tier(RankTier::Bronze).booster_packs
        + reward_for_tier(RankTier::Silver).booster_packs
        + reward_for_tier(RankTier::Gold).booster_packs;

    let first = claim_season_rewards(&mut standing, &mut meta);
    assert!(!first.already_claimed);
    assert_eq!(first.shards_granted, expected_shards);
    assert_eq!(first.packs_granted, expected_packs);
    assert_eq!(meta.shards, expected_shards);
    assert_eq!(
        first.granted_tiers,
        vec![RankTier::Bronze, RankTier::Silver, RankTier::Gold]
    );

    let second = claim_season_rewards(&mut standing, &mut meta);
    assert!(second.already_claimed);
    assert_eq!(second.shards_granted, 0);
    assert_eq!(second.packs_granted, 0);
    assert_eq!(meta.shards, expected_shards);

    // Exact zero-sum conservation for 4, 5, and 6-seat Commander pods.
    for seats in [4_usize, 5, 6] {
        let sum: i32 = (1..=seats as u8)
            .map(|p| zero_sum_commander_delta(seats, p))
            .sum();
        assert_eq!(sum, 0);
    }
}

#[test]
fn deterministic_showcase_digest_telemetry_and_json_roundtrip() {
    let report_a = run_ranked_season_ops_showcase().expect("showcase a");
    let report_b = run_ranked_season_ops_showcase().expect("showcase b");
    assert!(report_a.all_checks_passed);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert_eq!(report_a.shell_save_checksum, report_b.shell_save_checksum);

    let json_a = run_ranked_season_ops_showcase_json().expect("json a");
    let json_b = run_ranked_season_ops_showcase_json().expect("json b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    let decoded: RankedSeasonOpsReport = serde_json::from_str(&json_a).expect("deserialize report");
    assert_eq!(decoded, report_a);

    // Pure integer math helpers: isqrt_u64 exactness and g_factor_bps attenuation.
    assert_eq!(isqrt_u64(0), 0);
    assert_eq!(isqrt_u64(1), 1);
    assert_eq!(isqrt_u64(3), 1);
    assert_eq!(isqrt_u64(4), 2);
    assert_eq!(isqrt_u64(15), 3);
    assert_eq!(isqrt_u64(16), 4);
    let root_max = isqrt_u64(u64::MAX);
    assert_eq!(root_max, u64::from(u32::MAX));

    assert!(g_factor_bps(50) > g_factor_bps(150));
    assert!(g_factor_bps(150) > g_factor_bps(MAX_RD));
}
