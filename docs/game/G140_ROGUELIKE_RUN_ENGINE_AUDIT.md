# G140.325 Audit Report: `ef-roguelike-run-engine`

Pure-ASCII audit and hardening report for `crates/ef-roguelike-run-engine/src/` covering roguelike run progression, extraction/starter-deck retention, Ante/forfeiture safety, bounds/overflow, deterministic replay, and pure-ASCII diagnostics.

## Scope

- Modified:
  - `crates/ef-roguelike-run-engine/src/daily.rs`
  - `crates/ef-roguelike-run-engine/src/extraction_raid_and_loot_loop.rs`
  - `crates/ef-roguelike-run-engine/src/map.rs`
- Added: `crates/ef-roguelike-run-engine/tests/g140_roguelike_run_engine_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Prefix-only empty seed acceptance in `daily.rs`**:
   - Previously `verify_daily_challenge_seed` checked `trimmed.is_empty()` before `parse_seed_key(trimmed)`, allowing `"daily:"`, `"weekly:"`, and whitespace-padded variants to verify as `verified: true` with an empty ISO key.
   - Fix: reject empty `iso_key.trim()` after stripping the prefix with `verified: false`, `score: 0`, and a pure-ASCII failure reason.
2. **Loot item-kind mismatch silently merged in `extraction_raid_and_loot_loop.rs`**:
   - Previously `ExtractionRaidLedger::add_loot_to_satchel` matched solely on `s.item_id == item_id`, silently merging distinct `RaidLootItemKind` entries sharing an `item_id`.
   - Fix: fail closed with `RaidTransitionError::InvalidTransition { from: self.phase, action: "add_loot_kind_mismatch" }` when `existing.kind != kind`.
3. **Unbounded `layer_count` in `map.rs`**:
   - Previously `generate_run_map` only applied a lower bound (`MIN_RUN_LAYERS`), allowing extreme `layer_count` values (such as `usize::MAX`) to cause OOM or `u32` node ID saturation.
   - Fix: added `MAX_RUN_LAYERS` (`64`) and clamped `layer_count.clamp(MIN_RUN_LAYERS, MAX_RUN_LAYERS)`.
4. **Verified clean invariants**:
   - All 6 source files under `crates/ef-roguelike-run-engine/src/` are pure ASCII with `#![forbid(unsafe_code)]`.
   - Both `#[cfg(kani)]` harnesses in `extraction_raid_and_loot_loop.rs` remain untouched and prove exact conservation and immutable protection of banked stash, learned GemCAD designs, and starter decks.
   - `modifiers.rs` uses saturating/widening integer math and floors player/enemy starting life at `1`.

## Regression Coverage

`crates/ef-roguelike-run-engine/tests/g140_roguelike_run_engine_audit_tests.rs`:
1. `verify_daily_challenge_rejects_prefix_only_empty_seed_keys`
2. `extraction_raid_rejects_mismatched_item_kind_and_preserves_immutable_assets`
3. `run_map_clamps_extreme_layer_counts_and_ascension_run_is_deterministic`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-roguelike-run-engine -- --check`
- `cargo clippy -j 2 -p ef-roguelike-run-engine --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-roguelike-run-engine --lib --test g140_roguelike_run_engine_audit_tests --test g140_roguelike_run_engine_qa_tests --test extraction_raid_and_loot_loop_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
