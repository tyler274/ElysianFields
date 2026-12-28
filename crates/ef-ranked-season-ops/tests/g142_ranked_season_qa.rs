#![forbid(unsafe_code)]

use ef_ranked_season_ops::{
    ALL_RANK_TIERS, BPS_SCALE, Glicko2Profile, MAX_INACTIVE_DAYS_CAP, MAX_RATING_CEIL,
    MAX_SEASON_REWARD_COINS, MAX_TIER_ORDINAL, MIN_RATING_FLOOR, MatchOutcome, PodPlacementEntry,
    RatingConfig, RewardClaimError, SeasonRewardClaimLedger, apply_rd_inactivity_decay,
    apply_season_rating_decay_pure, isqrt_u64, reward_for_tier, run_ranked_season_ops_showcase,
    run_ranked_season_ops_showcase_json, soft_reset_tier, tier_reward_cap_pure,
    try_claim_tier_reward_mask_pure, update_1v1, update_commander_pod, zero_sum_commander_delta,
};

#[test]
fn rating_decay_monotonicity_floor_safety_and_reward_claim_ledger() {
    // Decay never increases rating, caps inactive days at MAX_INACTIVE_DAYS_CAP, and respects floor.
    let grace = apply_season_rating_decay_pure(2_000, 1_200, 7);
    assert_eq!(grace.decay_applied, 0);
    assert_eq!(grace.rating_after, 2_000);

    let d30 = apply_season_rating_decay_pure(2_000, 1_200, 30);
    let d90 = apply_season_rating_decay_pure(2_000, 1_200, 90);
    let d_max = apply_season_rating_decay_pure(2_000, 1_200, u16::MAX);
    assert!(d30.rating_after <= grace.rating_after);
    assert!(d90.rating_after <= d30.rating_after);
    assert_eq!(d_max.effective_inactive_days, MAX_INACTIVE_DAYS_CAP);
    assert_eq!(d_max.rating_after, d90.rating_after);
    assert!(d_max.rating_after >= 1_200);

    // Extreme rating inputs clamp to [MIN_RATING_FLOOR, MAX_RATING_CEIL].
    let low = apply_season_rating_decay_pure(0, 0, 10);
    assert_eq!(low.rating_before, MIN_RATING_FLOOR);
    assert_eq!(low.rating_after, MIN_RATING_FLOOR);

    let high = apply_season_rating_decay_pure(u32::MAX, 0, 0);
    assert_eq!(high.rating_before, MAX_RATING_CEIL);

    // Reward claim ledger enforces single-claim idempotency and rejects invalid/unreached tiers.
    let mut ledger = SeasonRewardClaimLedger::new(2);
    assert_eq!(
        ledger.claim_tier(MAX_TIER_ORDINAL + 1),
        Err(RewardClaimError::InvalidTierOrdinal {
            tier: MAX_TIER_ORDINAL + 1,
        })
    );
    assert_eq!(
        ledger.claim_tier(3),
        Err(RewardClaimError::TierNotReached {
            requested: 3,
            highest_achieved: 2,
        })
    );
    let p2 = ledger.claim_tier(2).expect("tier 2 claims once");
    assert_eq!(p2, tier_reward_cap_pure(2));
    assert_eq!(
        ledger.claim_tier(2),
        Err(RewardClaimError::AlreadyClaimed { tier: 2 })
    );
    let (_, re_payout, re_ok) = try_claim_tier_reward_mask_pure(ledger.claimed_mask, 2, 2);
    assert!(!re_ok);
    assert_eq!(re_payout, 0);

    let mut max_ledger = SeasonRewardClaimLedger::new(MAX_TIER_ORDINAL);
    let mut total = 0u64;
    for t in 0..=MAX_TIER_ORDINAL {
        total += max_ledger.claim_tier(t).expect("each tier claims once");
    }
    assert_eq!(max_ledger.total_coins_granted, total);
    assert!(total <= MAX_SEASON_REWARD_COINS);
}

#[test]
fn glicko_updates_config_validation_and_commander_pod_bounds() {
    let cfg = RatingConfig::default();
    assert!(cfg.validate().is_ok());

    let bad_floor = RatingConfig {
        rating_floor: 2_000,
        rating_ceiling: 2_000,
        ..cfg.clone()
    };
    assert!(bad_floor.validate().is_err());

    let bad_rd = RatingConfig {
        min_rd: 0,
        ..cfg.clone()
    };
    assert!(bad_rd.validate().is_err());

    let bad_vol = RatingConfig {
        min_volatility_bps: 1_500,
        max_volatility_bps: 1_200,
        ..cfg.clone()
    };
    assert!(bad_vol.validate().is_err());

    let bad_k = RatingConfig {
        k_base: 0,
        ..cfg.clone()
    };
    assert!(bad_k.validate().is_err());

    let mut a = Glicko2Profile::new();
    let mut b = Glicko2Profile::new();
    let pair = update_1v1(&mut a, &mut b, MatchOutcome::Win, &cfg).expect("valid 1v1 update");
    assert!(pair.player_a.new_rating >= pair.player_a.old_rating);
    assert!(pair.player_b.new_rating <= pair.player_b.old_rating);

    // Zero-sum commander delta helper sums to exactly 0 across 4p/5p/6p pods.
    for seats in 4..=6usize {
        let total: i32 = (1..=seats as u8)
            .map(|p| zero_sum_commander_delta(seats, p))
            .sum();
        assert_eq!(total, 0);
    }
    let rd_before = a.rd;
    let decayed = apply_rd_inactivity_decay(&mut a, 100, &cfg).expect("rd decay succeeds");
    assert!(decayed.new_rd >= rd_before && decayed.new_rd <= cfg.max_rd);
    assert_eq!(isqrt_u64(0), 0);
    assert_eq!(isqrt_u64(144), 12);
    assert_eq!(BPS_SCALE, 10_000);

    // 4-player Commander pod rejects invalid seat counts (< 4 or > 6) and duplicate seats.
    let mut too_small = vec![PodPlacementEntry {
        player_id: "p1".to_owned(),
        placement: 1,
        profile: a.clone(),
    }];
    assert!(update_commander_pod(&mut too_small, &cfg).is_err());

    let mut dup_seats = vec![
        PodPlacementEntry {
            player_id: "p1".to_owned(),
            placement: 1,
            profile: a.clone(),
        },
        PodPlacementEntry {
            player_id: "p1".to_owned(),
            placement: 2,
            profile: b.clone(),
        },
        PodPlacementEntry {
            player_id: "p3".to_owned(),
            placement: 3,
            profile: b.clone(),
        },
        PodPlacementEntry {
            player_id: "p4".to_owned(),
            placement: 4,
            profile: b,
        },
    ];
    assert!(update_commander_pod(&mut dup_seats, &cfg).is_err());
}

#[test]
fn season_reset_tier_rewards_and_showcase_are_monotonic_and_deterministic() {
    let mut prev_shards = 0u32;
    for tier in ALL_RANK_TIERS {
        let grant = reward_for_tier(tier);
        assert!(grant.shards >= prev_shards);
        prev_shards = grant.shards;
        let (reset_tier, shield) = soft_reset_tier(tier);
        assert!(ALL_RANK_TIERS.contains(&reset_tier));
        let _ = shield;
    }

    let r1 = run_ranked_season_ops_showcase().expect("showcase 1 succeeds");
    let r2 = run_ranked_season_ops_showcase().expect("showcase 2 succeeds");
    assert_eq!(r1, r2);
    let j1 = run_ranked_season_ops_showcase_json().expect("json 1 succeeds");
    let j2 = run_ranked_season_ops_showcase_json().expect("json 2 succeeds");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
}
