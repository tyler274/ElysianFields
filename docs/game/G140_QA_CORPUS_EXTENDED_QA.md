# G140 QA Report: `ef-qa-corpus-extended`

## Scope
Added offline QA integration tests in `crates/ef-qa-corpus-extended/tests/g140_qa_corpus_extended_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering fail-closed readiness scorecard tampering cases, token-wipe/Monarch/Goad boundary invariants, soak axis uniqueness/serde round-trips, and zero-seed end-to-end execution. Zero `src/` or `Cargo.toml`/`Cargo.lock` edits.

## Test Coverage
1. `scorecard_fail_closed_matrix_and_overflow_safety`
   - Confirms duplicate-axis substitution, extra axis beyond canonical 11, mismatched `total_axes`/`results.len()`, mismatched `passed_axes`, mismatched `total_violations`, and `all_passed == false` all fail closed.
   - Verifies saturating violation summation handles `usize::MAX` across multiple axes without overflowing.
2. `token_wipe_monarch_and_goad_boundary_invariants`
   - Covers `check_token_wipe_conservation_pure` for zero wipe, overkill wipe, and `u64::MAX` saturation.
   - Covers `transfer_monarch_on_combat_damage` for zero damage, non-monarch defender, transfer, and idempotent self-hit.
   - Covers the full `validate_goaded_attack_pure` legality matrix (self-attack, non-goader available, forced goader fallback).
   - Verifies `run_complex_board_state_qa_suite` determinism across repeated calls.
3. `soak_axis_names_unique_serde_roundtrip_and_zero_seed_run`
   - Confirms all 11 `SoakAxisKind::ALL` identifiers are unique and round-trip through `serde_json`.
   - Verifies `run_extended_qa_soak(0)` passes all 11 axes with zero violations and satisfies `compute_release_readiness_scorecard`.

## Observations
- No bugs requiring `src/` changes were found.
