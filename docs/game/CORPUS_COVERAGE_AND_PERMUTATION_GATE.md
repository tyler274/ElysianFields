# MTG Corpus Verifier: Coverage & 4-Seat Permutation Gate

Module: `crates/ef-mtg-corpus-verifier/src/coverage_and_permutation_gate.rs`
Tests: `crates/ef-mtg-corpus-verifier/tests/coverage_and_permutation_gate_tests.rs`

## Guarantees

- **Rule-Family Coverage Accounting (`tally_rule_family_coverage`, `compute_coverage_bps`)**:
  Deterministic `BTreeMap`/`BTreeSet` tally across all five corner-case rule
  families (`Cr613Layers`, `Cr603Apnap`, `Cr616Replacements`, `Cr903Commander`,
  `Cr702Combat`) using exact integer BPS (`0..=10_000`, zero floats).
- **Fail-Closed Coverage Gate (`evaluate_coverage_gate`)**:
  Rejects runs with unresolved violations (`UnresolvedViolations`), coverage
  below threshold (`CoverageBelowThreshold`), or any missing required rule
  family (`MissingRuleFamily`).
- **4-Seat Permutation Bijection & Parity (`verify_four_seat_permutation_parity`)**:
  Validates all `24` (`4!`) seat permutations form strict bijections over
  `{0, 1, 2, 3}` and produce identical canonical seat-bag digests reusing
  `crate::coverage::fnv1a_64` (`ef_core::digest`, zero new `fnv1a_*` helpers).
- **Formal Coverage (zero assumption escapes)**:
  - `prove_coverage_bps_bounded_and_exact_endpoints`
  - `prove_four_seat_bijection_exact_mask`
