#![forbid(unsafe_code)]

use ef_ranked_season_ops::{
    ALL_RANK_TIERS, Glicko2Profile, MAX_RATING_CEIL, MIN_RATING_FLOOR, MatchOutcome,
    MatchmakerConfig, RatingConfig, compute_mythic_cohort_ranks, effective_rating_band,
    reward_for_tier, soft_reset_tier, update_1v1,
};

#[test]
fn ranked_tier_reset_and_rewards_stay_monotonic_and_bounded() {
    let mut prev_shards = 0u32;
    for (idx, tier) in ALL_RANK_TIERS.iter().copied().enumerate() {
        let (reset, _) = soft_reset_tier(tier);
        let reset_idx = ALL_RANK_TIERS
            .iter()
            .position(|t| *t == reset)
            .expect("reset tier exists");
        assert!(reset_idx <= idx, "soft reset must never promote a tier");

        let grant = reward_for_tier(tier);
        assert!(grant.shards >= prev_shards);
        prev_shards = grant.shards;
    }

    assert!(compute_mythic_cohort_ranks(&[]).is_empty());
    let mm = MatchmakerConfig::default();
    assert!(effective_rating_band(0, &mm) <= mm.max_rating_band);
    assert_eq!(effective_rating_band(10_000, &mm), mm.max_rating_band);
}

#[test]
fn glicko_repeated_wins_and_losses_clamp_to_rating_bounds_deterministically() {
    let cfg = RatingConfig::default();
    let mut p1_a = Glicko2Profile::new();
    let mut p2_a = Glicko2Profile::new();
    let mut p1_b = p1_a.clone();
    let mut p2_b = p2_a.clone();

    for _ in 0..40 {
        let _ = update_1v1(&mut p1_a, &mut p2_a, MatchOutcome::Win, &cfg).expect("win a");
        let _ = update_1v1(&mut p1_b, &mut p2_b, MatchOutcome::Win, &cfg).expect("win b");
    }
    assert_eq!(p1_a, p1_b);
    assert_eq!(p2_a, p2_b);
    assert!(p1_a.rating >= MIN_RATING_FLOOR as i32);
    assert!(p1_a.rating <= MAX_RATING_CEIL as i32);
    assert!(p2_a.rating >= MIN_RATING_FLOOR as i32);
    assert!(p2_a.rating <= MAX_RATING_CEIL as i32);
    assert!(p1_a.rating > p2_a.rating);
}
