//! Ranked season ladders, deterministic Glicko-2/Elo ratings, matchmaking bands, rewards, and telemetry ops.

#![forbid(unsafe_code)]

pub mod error;
pub mod ladder;
pub mod matchmaker;
pub mod rank_tier_decay_and_reward_bounds;
pub mod rating;
pub mod report;
pub mod telemetry;

pub use error::RankedOpsError;
pub use ladder::{
    ALL_RANK_TIERS, CommanderSeasonPodReceipt, DEFAULT_PROMOTION_SHIELD_MATCHES, MythicCohortEntry,
    RankedMatchReceipt, RewardGrantReceipt, SeasonResetConfig, SeasonResetReceipt, SeasonStanding,
    TierRewardGrant, apply_commander_pod_placements, apply_ranked_match, claim_season_rewards,
    compute_mythic_cohort_ranks, reward_for_tier, soft_reset_tier, soft_season_reset,
    sync_standing_to_shell,
};
pub use matchmaker::{
    FormedMatch, MatchRejectionReason, MatchTickResult, MatchmakerConfig, MatchmakerQueue,
    QueueEntry, QueueFormat, RegionCode, effective_latency_cap_ms, effective_rating_band,
};
pub use rank_tier_decay_and_reward_bounds::{
    DECAY_POINTS_PER_DAY, GRACE_INACTIVE_DAYS, MAX_INACTIVE_DAYS_CAP, MAX_RATING_CEIL,
    MAX_SEASON_REWARD_COINS, MAX_TIER_ORDINAL, MIN_RATING_FLOOR,
    RANKED_DECAY_REWARD_KANI_HARNESS_COUNT, RatingDecayOutcome, RewardClaimError,
    SeasonRewardClaimLedger, apply_season_rating_decay_pure, tier_reward_cap_pure,
    try_claim_tier_reward_mask_pure,
};
pub use rating::{
    BPS_SCALE, DEFAULT_VOLATILITY_BPS, Glicko2Profile, MAX_VOLATILITY_BPS, MIN_VOLATILITY_BPS,
    MatchOutcome, PodPlacementEntry, PodRatingBatch, PodRatingOutcome, RatingConfig, RatingUpdate,
    RatingUpdatePair, RdDecayDelta, apply_rd_inactivity_decay, g_factor_bps, isqrt_u64, update_1v1,
    update_commander_pod, zero_sum_commander_delta,
};
pub use report::{
    RankedSeasonOpsReport, run_ranked_season_ops_showcase, run_ranked_season_ops_showcase_json,
};
pub use telemetry::{
    GroupWinRate, MatchTelemetryRecord, SeasonTelemetryReport, TelemetryAnomaly,
    TelemetryThresholds, compute_percentile_u32, rollup_season_telemetry,
};
