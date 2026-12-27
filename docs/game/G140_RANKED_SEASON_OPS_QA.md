# G140.168 QA: `ef-ranked-season-ops`

Clean-room integration QA suite verifying season rollover and MMR decay bounds,
rank tier monotonicity, Commander zero-sum conservation, idempotent reward
claims, and deterministic showcase digests.

## Test File

- `crates/ef-ranked-season-ops/tests/g140_ranked_season_ops_qa_tests.rs`

## Coverage

1. `season_rollover_mmr_decay_bounds_and_invalid_transitions`: verifies extreme
   clamping and non-increasing monotonicity in `apply_season_rating_decay_pure`,
   symmetric compression toward `anchor_mmr` and state clearing in
   `soft_season_reset`, `retention_bps` clamping, rejection of non-advancing
   season transitions, and pure-ASCII `RatingConfig::validate` errors.
2. `rank_tier_monotonicity_commander_zero_sum_and_reward_conservation`: verifies
   monotonicity of `soft_reset_tier`, strictly rising `reward_for_tier` and
   `tier_reward_cap_pure` bounded by `MAX_SEASON_REWARD_COINS`, unchanged-state
   rejection in `try_claim_tier_reward_mask_pure`, idempotent cumulative payouts
   in `claim_season_rewards`, and exact zero-sum `zero_sum_commander_delta`
   totals across 4-, 5-, and 6-seat pods.
3. `deterministic_showcase_digest_telemetry_and_json_roundtrip`: verifies
   byte-identical pure-ASCII JSON, report digest, and shell save checksum from
   `run_ranked_season_ops_showcase()`, lossless `RankedSeasonOpsReport` JSON
   round-trips, `isqrt_u64` exactness through `u64::MAX`, and monotonic
   `g_factor_bps` attenuation.
