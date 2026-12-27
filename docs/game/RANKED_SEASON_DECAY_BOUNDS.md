# Ranked Season Decay & Reward Claim Bounds

Module: `crates/ef-ranked-season-ops/src/rank_tier_decay_and_reward_bounds.rs`
Tests: `crates/ef-ranked-season-ops/tests/rank_tier_decay_and_reward_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guards
reusing `rating::BPS_SCALE` (zero new local hash helpers).

## Invariants

1. **Monotonic Season-Reset Rating Decay**:
   - `apply_season_rating_decay_pure` caps inactive days to
     `MAX_INACTIVE_DAYS_CAP = 90`, grants a `7`-day grace window, decays
     `10` points/day beyond grace, never increases rating, never drops below
     the clamped floor, and is monotonically non-increasing in `inactive_days`.
2. **Idempotent Bounded Reward Claim Ledger**:
   - `try_claim_tier_reward_mask_pure` and `SeasonRewardClaimLedger` enforce
     single-claim per tier (`0..=5`), reject unreached/invalid tiers, and cap
     cumulative payouts at `MAX_SEASON_REWARD_COINS = 50_000`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`RANKED_DECAY_REWARD_KANI_HARNESS_COUNT == 2`):

1. `verify_rating_decay_monotonic_and_floor_safe`
2. `verify_reward_claim_single_claim_and_cap_safe`
