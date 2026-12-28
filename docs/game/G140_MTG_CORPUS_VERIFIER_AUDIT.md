# G140 Audit: `ef-mtg-corpus-verifier`

- **Crate**: `crates/ef-mtg-corpus-verifier`
- **Branch**: `feat/g140-mtg-corpus-verifier-audit`
- **Scope**: `src/` hardening + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Coverage-gate recomputation bypass (`src/coverage_and_permutation_gate.rs`)**:
   - `evaluate_coverage_gate` previously trusted precomputed `report.coverage_bps` and `report.covered_families` without cross-checking `report.counts_by_family` against `policy.min_scenarios_per_family.max(1)`.
   - Full-coverage (`10_000 bps`) gates now verify both `covered_families` membership and `counts_by_family >= min_per_family`, and partial-threshold gates recompute `actual_bps` from verified counts so tampered or stale deserialized reports fail closed.
   - Replaced `as u32` casts in `tally_rule_family_coverage` and `verify_four_seat_permutation_parity` with `u32::try_from(...).unwrap_or(u32::MAX)`.

2. **Fixture summary card-count omission and `wasm32` / saturation hardening (`src/runner.rs`, `src/coverage.rs`, `src/permutations.rs`, `src/main.rs`)**:
   - `list_fixture_summaries` previously omitted `expected_companions` from `expected_cards`; now sums all four zones with `saturating_add`.
   - Replaced `section_count(...) as usize` casts in `verify_single_fixture` with `usize::try_from(...).unwrap_or(usize::MAX)`.
   - Switched counter increments (`coverage.formats_covered`, `importer_formats_covered`, `positive_fixtures_count`, `negative_fixtures_count`, `mechanic_buckets`, `total_permutations`, and CLI error count) to `saturating_add`.

3. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - All 8 `src/*.rs` files are pure ASCII with zero production `unwrap()` / `expect()` / `panic!` calls and zero forbidden spoiler tokens/paths.
   - Canonical `ef_core::digest::{fnv1a_64, sha256_hex}` reused throughout (zero new local hash helpers).
   - Both unconditional zero-escape `#[cfg(kani)]` harnesses in `coverage_and_permutation_gate.rs` and both in `cr_corner_cases.rs` remain untouched.

## Verification

Added `crates/ef-mtg-corpus-verifier/tests/g140_mtg_corpus_verifier_audit_tests.rs` (3 tests) covering tampered coverage-gate reports, companion inclusion in fixture summaries + ASCII/spoiler hygiene, and extreme integer arithmetic in `apply_replacement_order`.
