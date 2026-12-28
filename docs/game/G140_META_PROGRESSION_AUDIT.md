# G140 Deep Audit: `ef-meta-progression`

Scope: all 6 source files under `crates/ef-meta-progression/src/` (`lib.rs`, `ascension.rs`, `cosmetics.rs`, `ladder.rs`, `save.rs`, `xp_level_and_unlock_tier_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Ladder Overflow / Infinite-Recursion Panic (`src/ladder.rs`)**:
   - `expected_win_bps(i32::MIN)` negated `i32::MIN`, causing debug panic or release stack overflow via infinite recursion. Switched to `rating_diff.saturating_neg()`.
   - Switched `mmr_delta: new_mmr - old_mmr` in `record_match_result` to `new_mmr.saturating_sub(old_mmr)` so tampered extreme `old_mmr` values never overflow.

2. **Ascension Reward Inflation & Truncation (`src/cosmetics.rs`)**:
   - `MetaProfile::grant_ascension_clear_rewards` clamped `new_max_ascension` to `MAX_ASCENSION` (`20`) while paying shards based on unclamped `cleared_level` (up to `255`). Clamped `eff_level = cleared_level.min(MAX_ASCENSION)` before reward computation.
   - Replaced truncating `as u32` casts in `campaign_milestone_shards` with `u32::try_from(...).unwrap_or(u32::MAX)`.

3. **Save Size, Ascension & v1 Migration Bounds (`src/save.rs`)**:
   - Added `MAX_META_SAVE_BYTES` (`256 KiB`) ceiling in `decode_and_verify_meta_save` before digest/JSON processing.
   - Rejected v2 saves carrying `max_ascension > MAX_ASCENSION` with `MetaProgressionError::InvalidAscensionLevel`.
   - Clamped `v1.mmr` into `MIN_MMR..=MAX_MMR` and skipped empty/whitespace-only cosmetic IDs in `migrate_v1_to_v2`.

4. **Pure-ASCII Cleanup (`src/lib.rs`)**:
   - Replaced `U+2013` en-dash in module doc comment with ASCII `-`. All 6 `src/*.rs` files are now 100% pure ASCII.
   - Verified `#![forbid(unsafe_code)]` at crate root and both zero-escape `#[cfg(kani)]` harnesses in `xp_level_and_unlock_tier_bounds.rs` untouched.

## Regression Tests Added

`crates/ef-meta-progression/tests/g140_meta_progression_audit_tests.rs` (3 tests):
- `expected_win_bps_and_record_match_result_handle_i32_extremes`
- `ascension_clear_rewards_clamp_above_max_ascension`
- `save_decode_and_v1_migration_enforce_size_mmr_ascension_and_id_bounds`
