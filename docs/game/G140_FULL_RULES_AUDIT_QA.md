# G140 Full MTG Rules Audit Fixture Coverage QA

Integration QA summary for `crates/ef-mtg-full-rules-audit/tests/g140_full_rules_audit_qa_tests.rs`.

## Verified Invariants

1. **Full fixture suite coverage & pass rate** (`full_fixture_suite_achieves_10000_bps_coverage_and_pass_rate`):
   - Runs all `112` deterministic fixtures across `7` categories (all IDs unique).
   - Verifies `coverage_bps == 10_000`, `pass_rate_bps == 10_000`, `skip_rate_bps == 0`, `failed == 0`, `skipped == 0`, and `passed + failed + skipped == total`.
   - Passes both `validate_coverage_and_pass_floors` and `validate_fixture_suite_coverage`.
2. **Full showcase determinism & subsystem conservation** (`full_rules_audit_showcase_passes_layers_subgames_and_determinism`):
   - Re-running `run_full_rules_audit_showcase()` yields identical reports and non-zero `audit_checksum`.
   - Both `layers_and_replacements` and `subgames` audits satisfy `10_000` bps coverage and `10_000` bps pass rate with zero failures and zero skips.
3. **Incremental outcome conservation** (`audit_outcome_recording_conserves_total_across_live_suite`):
   - Sequentially recording every live fixture outcome via `record_rule_audit_outcome` maintains `is_conserved() == true` at every step and terminates at `passed == total == 112`, `failed == 0`, `skipped == 0`.
