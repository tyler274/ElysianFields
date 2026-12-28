# G143.38 Triad Diff Harness, Formal Proofs, and Release Gate QA

## Summary

Audited and added targeted regression suites across:

- `crates/ef-diff-triad-harness` (`tests/g143_triad_harness_qa.rs`, 2 tests)
- `crates/ef-formal-proofs` (`tests/g143_formal_proofs_hygiene_qa.rs`, 2 tests)
- `crates/ef-live-release-gate` (`tests/g143_release_gate_qa.rs`, 2 tests)

Zero blocking production defects required modification in these three crates.
(Non-blocking note: `crates/ef-diff-triad-harness/src/report.rs` retains a local
`Fnv1a64` helper outside the scope of this QA task.)

## Coverage Added

- **`ef-diff-triad-harness`**: `mismatch_rate_bps_pure` edge cases, `check_triad_parity_accounting_pure` zero-budget and overflow checks, `evaluate_triad_parity_pure` error variants including sub-bps strict 0-bps failure, `evaluate_domain_checks_strict`, fail-closed `assemble_triad_report` when `failure_reasons` is non-empty, `triad_digest` sensitivity, `run_rfc6901_diff_probe()` determinism, and `probe_wcag_aa_contrast()`.
- **`ef-formal-proofs`**: direct `src/*.rs` scan verifying zero `kani::assume` escapes, pure ASCII, and exact `#[kani::proof]` harness count (`31` total: `19` core + `4` FV4 + `4` FV5 + `4` FV6); cross-module bounds checks across rating transfer, hair/damping, audio gain/limiting, heist/hitbox/summon compression, rounded-up life halving, `ceil_div_checked`, and deterministic `run_formal_proofs_showcase()`.
- **`ef-live-release-gate`**: Commercial vs NonCommercial voice licensing gate across baseline, leaked `ClonedWikiOgg`, cloned narrator lock break, and missing `fallback_voice_id` (`00613a3b-6460-4b4c-81df-13b06418310e`); `evaluate_release_gate` blocking proof escapes, Lean theorem regression, corpus outliers, and Commercial voice leaks; `GateVerdict::from_release_decision` and deterministic `compute_scorecard_signature`.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-diff-triad-harness -p ef-formal-proofs -p ef-live-release-gate -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-diff-triad-harness -p ef-formal-proofs -p ef-live-release-gate --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-diff-triad-harness -p ef-formal-proofs -p ef-live-release-gate --lib --tests`: PASS (`121/121`)
  - `ef-diff-triad-harness` (`32/32`): `lib` 0, `g140_diff_triad_harness_audit_tests` 3, `g140_diff_triad_harness_qa_tests` 3, `g143_triad_harness_qa` 2, `triad_diff_mismatch_and_budget_bounds_tests` 2, `triad_regression` 22
  - `ef-formal-proofs` (`42/42`): `lib` 30, `cross_layer_integration` 7, `g140_formal_proofs_audit_tests` 3, `g143_formal_proofs_hygiene_qa` 2
  - `ef-live-release-gate` (`47/47`): `lib` 0, `g140_live_release_gate_audit_tests` 3, `g140_live_release_gate_qa_tests` 3, `g141_live_release_gate_qa` 5, `g141_release_target_parity_qa` 3, `g143_release_gate_qa` 2, `live_release_gate_tests` 29, `release_gate_quorum_and_verdict_bounds_tests` 2
- `python3 scripts/check_wall.py`: PASS (`3787 file(s) scanned, 0 violations`)
