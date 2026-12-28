# G140.363 Commander Permutation Matrix Audit

## Scope

Audited and hardened `crates/ef-commander-permutation-matrix/src/` (9 Rust files, 2431 lines pre-fix):

- `axes.rs`
- `bridge.rs`
- `card_corpus_coverage_and_permutation_bounds.rs`
- `error.rs`
- `generator.rs`
- `lib.rs`
- `oracle.rs`
- `ratchet.rs`
- `report.rs`

Branch: `feat/g140-commander-permutation-matrix-audit` (base `46eb4a44`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **`crates/ef-commander-permutation-matrix/src/card_corpus_coverage_and_permutation_bounds.rs` & `src/lib.rs`**
   - `partition_shards` previously called `Vec::with_capacity(shard_count as usize)` with no upper bound, risking OOM abort on huge `shard_count` values (e.g., `u32::MAX`).
   - Added `pub const MAX_SHARD_COUNT: u32 = 65_536;` (re-exported from `lib.rs`) and `CoverageBpsError::ShardCountExceeded { shard_count, max_shards }`, enforced before allocation in `partition_shards`.
   - Left `compute_shard_range_pure` and both zero-escape `#[cfg(kani)]` proofs untouched.

2. **`crates/ef-commander-permutation-matrix/src/bridge.rs`** (`verify_corpus_report_json`)
   - Previously set `complete = report.pairwise_pairs_covered == report.pairwise_pairs_total && report.ratchet_result.passed`, which evaluated to `true` when both pair counts were `0`.
   - Required `report.pairwise_pairs_total > 0` before reporting `complete`.

3. **`crates/ef-commander-permutation-matrix/src/ratchet.rs`** (`validate_ratchet`)
   - Added consistency validation rejecting ratchets where `ordered_t2_pairs_covered < unordered_t2_pairs_covered` or `ordered_t2_pairs_covered > unordered_t2_pairs_covered.saturating_mul(2)`.

4. **`crates/ef-commander-permutation-matrix/src/generator.rs`** (`validate_pair_case`, `compute_expected_state`)
   - Verified `case.seat_permutation == case.seat_rotation.permutation()` in `validate_pair_case`.
   - Replaced `(life_totals[rival] + 1) / 2` with `life_totals[rival].saturating_add(1) / 2` in the `Subgame` arm of `compute_expected_state`.

5. **`crates/ef-commander-permutation-matrix/src/report.rs`** (`run_commander_permutation_matrix_showcase_result`, `run_commander_permutation_matrix_showcase_json`)
   - Replaced hardcoded `axes_covered: MechanicAxis::COUNT` in `metrics` with the measured `t2_per_axis_counts.len()`.
   - Replaced raw JSON error string interpolation with `serde_json::json!({ "all_passed": false, "error": err.to_string() }).to_string()` so error output is always valid JSON.

6. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, zero non-ASCII bytes across all 9 `src/*.rs` files, and intact zero-escape `#[cfg(kani)]` harnesses in `card_corpus_coverage_and_permutation_bounds.rs`.

## Regression Tests

Added `crates/ef-commander-permutation-matrix/tests/g140_commander_permutation_matrix_audit_tests.rs` (4 tests):

- `partition_shards_rejects_unbounded_shard_count_without_oom`
- `ratchet_validation_rejects_inconsistent_ordered_vs_unordered_counts`
- `validate_pair_case_rejects_mismatched_seat_permutation`
- `verify_corpus_report_json_does_not_treat_zero_of_zero_as_complete`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-permutation-matrix -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-permutation-matrix --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 6.26s)
- `cargo test -j 2 -p ef-commander-permutation-matrix --lib --test g140_commander_permutation_matrix_audit_tests --test g140_commander_permutation_matrix_qa_tests --test card_corpus_coverage_and_permutation_bounds_tests --test permutation_matrix --offline --locked`: PASS (31/31; build 30.72s)
  - `src/lib.rs` unit tests: 0 passed; 0 failed; 0 ignored (0.00s)
  - `tests/card_corpus_coverage_and_permutation_bounds_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_commander_permutation_matrix_audit_tests.rs`: 4 passed; 0 failed; 0 ignored (0.19s)
  - `tests/g140_commander_permutation_matrix_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.03s)
  - `tests/permutation_matrix.rs`: 22 passed; 0 failed; 0 ignored (0.04s)
- `python3 scripts/check_wall.py`: PASS (`3306 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
