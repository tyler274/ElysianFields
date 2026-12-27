# G140.332 Audit Report: `ef-ranked-season-ops`

Pure-ASCII audit and hardening report for `crates/ef-ranked-season-ops/src/` covering ranked/Elo rating math, NaN/div-by-zero/overflow guards, season rollover reset, reward bounds, and pure-ASCII diagnostics.

## Scope

- Modified:
  - `crates/ef-ranked-season-ops/src/matchmaker.rs`
  - `crates/ef-ranked-season-ops/src/ladder.rs`
  - `crates/ef-ranked-season-ops/src/rating.rs`
- Added: `crates/ef-ranked-season-ops/tests/g140_ranked_season_ops_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Wraparound in matchmaking band/latency widening (`matchmaker.rs`)**:
   - `effective_rating_band` cast `steps: u32` directly to `i32` (wrapping `u32::MAX` to `-1` and shrinking the band); `effective_latency_cap_ms` cast `steps: u32` directly to `u16` (wrapping at `65_536` steps).
   - Fix: saturate `steps` at `i32::MAX` / `u16::MAX` before scaling, and use `saturating_sub` for `rating_spread` calculations.
2. **Post-mutation opponent MMR leak in `apply_ranked_match` (`ladder.rs`)**:
   - `update_single_ladder_side(opponent, standing.ladder.mmr, ...)` previously read `standing.ladder.mmr` after `update_single_ladder_side(standing, ...)` had mutated it.
   - Fix: snapshot `pre_standing_mmr` and `pre_opp_mmr` before updating either side.
3. **Truncation & panic risk in `soft_season_reset` (`ladder.rs`) and `rating.rs`**:
   - `compressed as i32` in `soft_season_reset` could wrap when `old_mmr - anchor_mmr` exceeded `i32::MAX`. Fix: use `i32::try_from(compressed)` with signed saturation.
   - Clamping `profile.rating` directly against `(profile.rating_floor, config.rating_ceiling)` could panic when `profile.rating_floor > config.rating_ceiling`. Fix: clamp `effective_floor` into `[config.rating_floor, config.rating_ceiling]` first across `soft_season_reset`, `compute_single_update`, `update_1v1`, and `update_commander_pod`.
   - Used `saturating_sub` for `rating_delta` in `compute_single_update`.
4. **Verified clean invariants**:
   - All 8 `src/*.rs` files are 100% pure ASCII with zero floating-point math, zero `.unwrap()`/`.expect()`/`panic!`, and intact zero-escape `#[cfg(kani)]` harnesses in `rank_tier_decay_and_reward_bounds.rs`.

## Regression Coverage

`crates/ef-ranked-season-ops/tests/g140_ranked_season_ops_audit_tests.rs`:
1. `matchmaker_widening_saturates_without_wraparound_at_u32_max_wait`
2. `update_1v1_clamps_out_of_range_profile_floor_without_panicking`
3. `soft_season_reset_handles_extreme_mmr_offset_and_floor_without_truncation`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-ranked-season-ops -- --check`
- `cargo clippy -j 2 -p ef-ranked-season-ops --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-ranked-season-ops --lib --test g140_ranked_season_ops_audit_tests --test g140_ranked_season_ops_qa_tests --test rank_tier_decay_and_reward_bounds_tests --test ranked_season_ops_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
