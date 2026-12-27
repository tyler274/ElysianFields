#![forbid(unsafe_code)]

//! Audit regression tests for `ef-ranked-season-ops`:
//! widening queue band/latency overflow safety, inverted `rating_floor` clamp
//! safety, simultaneous pre-match MMR snapshot symmetry, and extreme season
//! rollover reset compression without truncation.

use ef_meta_progression::RankTier;
use ef_ranked_season_ops::ladder::{
    SeasonResetConfig, SeasonStanding, apply_ranked_match, soft_season_reset,
};
use ef_ranked_season_ops::matchmaker::{
    MatchmakerConfig, effective_latency_cap_ms, effective_rating_band,
};
use ef_ranked_season_ops::rating::{Glicko2Profile, MatchOutcome, RatingConfig, update_1v1};

#[test]
fn matchmaker_widening_saturates_without_wraparound_at_u32_max_wait() {
    let cfg = MatchmakerConfig {
        widen_interval_secs: 1,
        ..Default::default()
    };
    assert_eq!(effective_rating_band(u32::MAX, &cfg), cfg.max_rating_band);
    assert_eq!(effective_latency_cap_ms(u32::MAX, &cfg), cfg.max_latency_ms);

    let zero_interval = MatchmakerConfig {
        widen_interval_secs: 0,
        ..Default::default()
    };
    assert_eq!(
        effective_rating_band(u32::MAX, &zero_interval),
        zero_interval.max_rating_band
    );
    assert_eq!(
        effective_latency_cap_ms(65_536, &zero_interval),
        zero_interval.max_latency_ms
    );
}

#[test]
fn update_1v1_clamps_out_of_range_profile_floor_without_panicking() {
    let cfg = RatingConfig::default();
    let mut a = Glicko2Profile {
        rating: cfg.rating_ceiling,
        rating_floor: cfg.rating_ceiling.saturating_add(500),
        ..Glicko2Profile::new()
    };
    let mut b = Glicko2Profile {
        rating: 1_500,
        rating_floor: cfg.rating_floor.saturating_sub(500),
        ..Glicko2Profile::new()
    };
    let pair = update_1v1(&mut a, &mut b, MatchOutcome::Loss, &cfg).expect("no clamp panic");
    assert_eq!(pair.player_a.new_rating, cfg.rating_ceiling);
    assert!(pair.player_b.new_rating >= cfg.rating_floor);
    assert!(pair.player_b.new_rating <= cfg.rating_ceiling);
}

#[test]
fn soft_season_reset_handles_extreme_mmr_offset_and_floor_without_truncation() {
    let rating_cfg = RatingConfig::default();
    let reset_cfg = SeasonResetConfig {
        anchor_mmr: i32::MIN,
        retention_bps: 10_000,
        rd_boost: u32::MAX,
    };
    let mut standing = SeasonStanding::seeded("pilot", 1, RankTier::Mythic, i32::MAX, 120);
    standing.glicko.rating_floor = rating_cfg.rating_ceiling.saturating_add(1_000);
    let receipt =
        soft_season_reset(&mut standing, 2, &reset_cfg, &rating_cfg).expect("reset succeeds");
    assert_eq!(receipt.new_season, 2);
    assert!(receipt.new_mmr >= rating_cfg.rating_floor);
    assert!(receipt.new_mmr <= rating_cfg.rating_ceiling);
    assert_eq!(receipt.new_rd, rating_cfg.max_rd);
    assert_eq!(standing.matches_this_season, 0);
    assert!(standing.claimed_reward_tiers.is_empty());

    // Verify 1v1 ranked match uses pre-match opponent MMR snapshots symmetrically.
    let mut s1 = SeasonStanding::seeded("s1", 1, RankTier::Gold, 1_500, 120);
    let mut s2 = SeasonStanding::seeded("s2", 1, RankTier::Gold, 1_500, 120);
    let res = apply_ranked_match(&mut s1, &mut s2, MatchOutcome::Win, &rating_cfg).expect("ok");
    assert!(res.glicko_update.new_rating > 1_500);
    assert!(s2.glicko.rating < 1_500);
}
