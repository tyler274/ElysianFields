# G140 Divergent Universe Equations Audit

Scope: `crates/ef-divergent-universe-equations` (branch `feat/g140-divergent-universe-equations-audit`, base `0b42250e`).

## Summary

Deep code, arithmetic/recursion-safety, determinism, spoiler-tier, and clean-room audit of all thirteen source modules under `crates/ef-divergent-universe-equations/src/`:

- `src/ascension.rs` (144 lines)
- `src/curios.rs` (402 lines)
- `src/engine.rs` (922 lines after fix)
- `src/equation_activation_and_blessing_cap_bounds.rs` (256 lines; 2 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/equations.rs` (636 lines)
- `src/error.rs` (85 lines)
- `src/extraction_scaling_and_retention.rs` (283 lines; 2 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/interop.rs` (98 lines)
- `src/lib.rs` (61 lines)
- `src/occurrences.rs` (273 lines after fix)
- `src/paths.rs` (248 lines)
- `src/rng.rs` (133 lines after fix)
- `src/showcase.rs` (204 lines)

Crate-root `#![forbid(unsafe_code)]` is enabled, all thirteen `src/*.rs` files are now strictly pure ASCII, and all four zero-escape `#[cfg(kani)]` harnesses remain untouched.

## Findings and Fixes

1. **Unbounded recursion in `OccurrenceOutcome::Composite` (`src/engine.rs`)**:
   `apply_occurrence_outcome` recursed directly on `OccurrenceOutcome::Composite(items)` with no depth limit, risking stack overflow on deeply nested outcomes. Added `MAX_OUTCOME_DEPTH = 32` and threaded `depth` through `apply_occurrence_outcome_inner`.
2. **Weighted sampling overflow/32-bit bias (`src/occurrences.rs`)**:
   `select_weighted_outcome` used unchecked `.sum()` and clamped `total_weight` to `usize::MAX` via `rng.gen_range(bound)`. Switched weight accumulation to saturating `fold` and performed rejection sampling directly in `u64` via `rng.next_u64()` so host and `wasm32` produce identical unbiased rolls.
3. **Unchecked starting-fragment arithmetic (`src/engine.rs`)**:
   Replaced `+ mods.starting_fragments_delta` in `DivergentRunState::new` with `.saturating_add(mods.starting_fragments_delta)`.
4. **`.expect()` removal (`src/rng.rs`)**:
   Replaced both `.expect(...)` calls in `SplitMixExt::{gen_range, roll_bps}` with `.unwrap_or(0)`.
5. **Pure-ASCII doc-comment cleanup (`src/ascension.rs`, `src/engine.rs`, `src/interop.rs`, `src/lib.rs`, `src/showcase.rs`)**:
   Replaced literal `U+2013` en-dashes and `U+00D7` multiplication sign with ASCII `-` and `x`.

## Regression Tests Added

Added `crates/ef-divergent-universe-equations/tests/g140_divergent_universe_equations_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `deeply_nested_composite_occurrence_does_not_overflow_stack`
- `weighted_outcome_handles_weights_exceeding_u32_max`
- `all_zero_weights_and_empty_entries_return_none`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-divergent-universe-equations -- --check`: PASS
- `cargo clippy -j 2 -p ef-divergent-universe-equations --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 2.20s)
- `cargo test -j 2 -p ef-divergent-universe-equations --lib --tests --offline --locked`: PASS (33/33: lib 0, `divergent_equations` 22, `equation_activation_and_blessing_cap_bounds_tests` 2, `extraction_scaling_and_retention_tests` 2, `g140_divergent_universe_equations_audit_tests` 3, `g140_divergent_universe_equations_qa_tests` 4)
- `python3 scripts/check_wall.py`: PASS (3377 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `showcase.rs` retains 3 infallible fixture `.expect()` calls.
- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
