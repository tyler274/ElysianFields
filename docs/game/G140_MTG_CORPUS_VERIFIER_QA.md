# G140 MTG Corpus Verifier QA

Integration QA suite `crates/ef-mtg-corpus-verifier/tests/g140_mtg_corpus_verifier_qa_tests.rs`
validates three contracts strictly through the public API of `ef-mtg-corpus-verifier`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Rule-family coverage BPS accounting and pass-floor gating**:
   Checks `compute_coverage_bps` boundary semantics (`0`, partial ratios, clamping at
   `FULL_COVERAGE_BPS`), `tally_rule_family_coverage` over the built-in CR corner-case
   corpus, policy floor clamping, and fail-closed `evaluate_coverage_gate` rejections for
   `UnresolvedViolations`, `CoverageBelowThreshold`, and `MissingRuleFamily`.
2. **Four-seat bijection and permutation hash parity**:
   Checks all `4! = 24` canonical seat permutations, rejects duplicates and out-of-range
   seats via `InvalidPermutation`, verifies order-invariant canonical bag digests across
   forward and reversed batches, and verifies empty-slice stability.
3. **End-to-end verification and gate determinism**:
   Verifies `passed + failed == total`, `positive + negative == total`,
   `unique_card_count == unique_cards.len()`, 64-hex-char SHA-256 digest, Commander format
   filtering, repeat equality of `run_verification` and
   `run_corpus_coverage_and_permutation_gate`, and serde JSON round-tripping.
