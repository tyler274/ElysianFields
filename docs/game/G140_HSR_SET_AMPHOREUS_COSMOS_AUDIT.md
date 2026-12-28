# G140 Deep Audit: `ef-hsr-set-amphoreus-cosmos`

Scope: all 5 source files under `crates/ef-hsr-set-amphoreus-cosmos/src/` (`lib.rs`, `builders.rs`, `amphoreus.rs`, `cosmos.rs`, `set_collector_number_and_rarity_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Non-ASCII Em-Dashes in Source & Card Text (`src/amphoreus.rs`, `src/cosmos.rs`)**:
   - Replaced 5 `U+2014` em-dashes in `src/amphoreus.rs` (module doc comment plus `amp-026-chronicle-of-twelve-titans` modal ability modes and `rules_text`) with ASCII `-`.
   - Replaced 3 `U+2014` em-dashes in `src/cosmos.rs` (module doc comment plus `cos-003-welt-yang-sovereign-of-gravity` and `cos-004-march-7th-six-phased-blade` flavor text) with ASCII `-` / ` - `.
   - All 5 `src/*.rs` files and all rendered card/encounter/relic/precon/showcase strings are now 100% pure ASCII.

2. **Verified Invariants & Bounds**:
   - Crate root (`src/lib.rs`) and bounds module (`src/set_collector_number_and_rarity_bounds.rs`) both enforce `#![forbid(unsafe_code)]`.
   - Both zero-escape `#[cfg(kani)]` harnesses in `src/set_collector_number_and_rarity_bounds.rs` remain intact and untouched.
   - `validate_sequential_collector_numbers_pure` bounds execution to at most `set_size + 1` iterations on duplicate inputs (capped at `MAX_SET_SIZE = 1_000`).
   - All 28 `AMP` cards have `min_spoiler_book >= 4`, all 28 `COS` cards have `min_spoiler_book >= 3`, collector numbers parse sequentially to `1..=28`, rarity distributions conserve exactly to `28`, and zero restricted v4.x tokens appear anywhere in either pack.

## Non-Blocking Observations / Deferred Design Notes

- Several cards have minor text drift between structured `AbilitySpec` summaries and `rules_text` (notably `cos-007-dr-veritas-ratio-chalk-arbiter`, `amp-018-coreflame-of-strife`, `amp-010-cerydra-law-of-imperium`, `cos-014-aeon-aspect-elation`, and `cos-018-rail-spark-engineer`). Left unchanged to avoid altering card balance/design prose outside a clean-room/hardening audit.
- `src/lib.rs` showcase helpers use `.expect(...)` over fixed built-in static packs (verified passing; public signatures unchanged).

## Regression Tests Added

`crates/ef-hsr-set-amphoreus-cosmos/tests/g140_hsr_set_amphoreus_cosmos_audit_tests.rs` (3 tests):
- `both_packs_and_showcase_json_are_strictly_pure_ascii`
- `pack_rarity_distributions_collector_numbers_and_spoiler_gates_hold`
- `oversized_duplicate_collector_slice_rejects_immediately`
