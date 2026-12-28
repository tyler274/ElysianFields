# G140 Diff Gameplay Audit

Scope: `crates/ef-diff-gameplay` (branch `feat/g140-diff-gameplay-audit`, base `74d6567d`).

## Summary

Deep code, recursion/fuzz-bounds, privacy-oracle, and clean-room audit of all six source modules under `crates/ef-diff-gameplay/src/`:

- `src/fuzzer.rs` (500 lines after fix)
- `src/lib.rs` (57 lines after fix)
- `src/oracles.rs` (2397 lines)
- `src/privacy_oracles.rs` (1120 lines after fix; 2 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/state_diff.rs` (287 lines after fix)
- `src/suite.rs` (60 lines after fix)

All six `src/*.rs` files contain pure ASCII only, zero `unsafe` exists across the crate, and both zero-escape `#[cfg(kani)]` harnesses in `privacy_oracles.rs` remain untouched.

## Findings and Fixes

1. **Missing crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`)**:
   Added `#![forbid(unsafe_code)]` at crate root.
2. **Unbounded recursion depth in JSON diff and hashing (`src/state_diff.rs`)**:
   `diff_recursive` and `hash_json_value` recursed without a depth cap, risking stack overflow on deeply nested `serde_json::Value` trees. Added `MAX_JSON_DIFF_DEPTH = 64`: `diff_recursive` emits `<max_depth_exceeded>` error divergences on differing deep subtrees and `hash_json_value` emits marker byte `0xFE`.
3. **Unbounded differential fuzzer config and divergence collection (`src/fuzzer.rs`)**:
   `run_differential_fuzz` ran arbitrary `seed_count`/`steps_per_seed` and accumulated an unbounded `divergences` vector. Added `MAX_FUZZ_SEEDS = 1_024`, `MAX_FUZZ_STEPS_PER_SEED = 1_024`, and `MAX_RECORDED_DIVERGENCES = 1_024`, tracking `saw_error_divergence` so `passed` stays `false` even when recorded entries are truncated.
4. **Phantom and duplicate projected seats ignored (`src/privacy_oracles.rs`)**:
   `compare_seat_redacted_parity` matched each authoritative seat against only the first matching `seat_id` in `proj.seats`, missing extra phantom seats and duplicate `seat_id` entries. Added projected seat count parity validation and duplicate `seat_id` detection (both `FatalRulesMismatch`).
5. **Unchecked divergence sum (`src/suite.rs`)**:
   Replaced `oracles.iter().map(|o| o.divergences.len()).sum()` with `fold(0usize, |acc, o| acc.saturating_add(o.divergences.len()))`.

## Regression Tests Added

Added `crates/ef-diff-gameplay/tests/g140_diff_gameplay_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `state_diff_and_json_hash_cap_deep_recursion`
- `privacy_oracle_flags_phantom_and_duplicate_projected_seats`
- `fuzzer_clamps_excessive_seed_count`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-diff-gameplay -- --check`: PASS
- `cargo clippy -j 2 -p ef-diff-gameplay --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 3.28s)
- `cargo test -j 2 -p ef-diff-gameplay --lib --tests --offline --locked`: PASS (18/18: lib 0, `diff_gameplay` 8, `g140_diff_gameplay_audit_tests` 3, `g140_diff_gameplay_qa_tests` 3, `privacy_oracles_tests` 4)
- `python3 scripts/check_wall.py`: PASS (3371 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `oracles.rs` and `fuzzer.rs` retain deterministic setup `.expect()` calls on fixed internal test harnesses.
- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
