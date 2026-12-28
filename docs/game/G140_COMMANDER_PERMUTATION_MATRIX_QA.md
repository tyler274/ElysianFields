# G140.206: `ef-commander-permutation-matrix` QA Verification

## Scope
Integration QA suite in `crates/ef-commander-permutation-matrix/tests/g140_commander_permutation_matrix_qa_tests.rs` exercising the public API of `ef-commander-permutation-matrix` with zero source edits and zero new dependencies.

## Verified Invariants
- **Coverage Bounds, Shard Conservation, and Budget Clamping**:
  - `coverage_bps_checked_pure` fails closed on `total == 0` and `covered > total`, and computes exact floor basis points across `0..=u64::MAX`.
  - `assert_monotonic_coverage_pure` rejects regressions and accepts equal or higher coverage bps.
  - `cartesian_product_saturating` returns `0` for empty or zero-axis slices and saturates on `u64` overflow.
  - `clamp_permutation_budget_pure` caps budgets at `min(cap, MAX_PERMUTATION_BUDGET)` with exact truncation flag semantics.
  - `partition_shards` / `compute_shard_range_pure` reject zero shard count and out-of-bounds indices, and produce contiguous disjoint ranges conserving `total`.
  - `digest_coverage_and_shards` is deterministic and sensitive to coverage bps mutations.
- **Duplicate and Impossible Combo Rejection Plus Ratchet Enforcement**:
  - `generate_t2_matrix()` emits all 132 ordered / 66 unordered distinct pairs passing `validate_pair_case` and `verify_t2_coverage`.
  - `validate_pair_case` rejects self-pairs (`primary_axis == secondary_axis`), unsorted `unordered_key`, and empty `cr_citations`.
  - `verify_t2_coverage` detects missing ordered pairs and does not inflate unique counts when duplicate pairs are appended.
  - `verify_t3_coverage` rejects duplicate-axis triples and triples whose sorted `execution_order` does not match `axes`.
  - `enforce_permutation_ratchet` fails closed on regressed coverage and nonzero `unverified_mismatches`, and `parse_permutation_ratchet_json` rejects `schema_version == 0`.
- **Deterministic Matrix Digests and Showcase Round-Trip**:
  - `digest_t2_matrix` and `digest_t3_triples` are deterministic across runs and change when case order or seeds change.
  - `run_commander_permutation_matrix_showcase()` and `run_commander_permutation_matrix_showcase_json()` are byte-identical across runs, report `all_passed == true`, and round-trip cleanly via `serde_json`.
