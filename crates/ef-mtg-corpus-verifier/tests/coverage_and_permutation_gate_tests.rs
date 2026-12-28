//! Integration tests for rule-family coverage gating and 4-seat permutation parity.

use ef_mtg_corpus_verifier::{
    CoverageGateError, CoverageGatePolicy, FULL_COVERAGE_BPS, RuleFamily,
    canonical_four_seat_permutations, compute_coverage_bps, evaluate_coverage_gate,
    is_valid_four_seat_bijection, run_corpus_coverage_and_permutation_gate,
    run_cr_corner_case_corpus, tally_rule_family_coverage, verify_four_seat_permutation_parity,
};

#[test]
fn corpus_gate_passes_full_coverage_and_all_24_permutations() {
    let policy = CoverageGatePolicy::default();
    let r1 = run_corpus_coverage_and_permutation_gate(policy).expect("full gate passes");
    let r2 = run_corpus_coverage_and_permutation_gate(policy).expect("deterministic re-run");
    assert_eq!(r1, r2);
    assert_eq!(r1.coverage.coverage_bps, FULL_COVERAGE_BPS);
    assert_eq!(r1.coverage.covered_family_count, 5);
    assert_eq!(r1.coverage.total_family_count, 5);
    assert_eq!(r1.coverage.unresolved_violations, 0);
    assert!(r1.coverage.total_scenarios > 0);
    assert_eq!(r1.permutation_parity.permutations_checked, 24);
    assert!(r1.permutation_parity.all_bijections_valid);
    assert!(r1.permutation_parity.all_digests_matched);
    assert_eq!(r1.gate_digest_hex.len(), 16);
}

#[test]
fn coverage_gate_fails_closed_on_violations_or_missing_family() {
    let cr = run_cr_corner_case_corpus().expect("corner-case corpus ok");

    // Unresolved violations must fail closed.
    let with_err = tally_rule_family_coverage(&cr, 1, 2);
    assert!(matches!(
        evaluate_coverage_gate(&with_err, CoverageGatePolicy::default()),
        Err(CoverageGateError::UnresolvedViolations { count: 2 })
    ));

    // Missing family drops coverage below 10_000 bps and fails closed.
    let mut missing = tally_rule_family_coverage(&cr, 1, 0);
    missing.covered_families.remove(&RuleFamily::Cr702Combat);
    missing.covered_family_count = 4;
    missing.coverage_bps = compute_coverage_bps(4, 5);
    assert_eq!(missing.coverage_bps, 8_000);
    assert!(matches!(
        evaluate_coverage_gate(&missing, CoverageGatePolicy::default()),
        Err(CoverageGateError::CoverageBelowThreshold {
            actual_bps: 8_000,
            required_bps: 10_000,
        })
    ));

    // Explicit missing family even if threshold somehow satisfied.
    let mut inconsistent = tally_rule_family_coverage(&cr, 1, 0);
    inconsistent
        .covered_families
        .remove(&RuleFamily::Cr613Layers);
    assert!(matches!(
        evaluate_coverage_gate(&inconsistent, CoverageGatePolicy::default()),
        Err(CoverageGateError::MissingRuleFamily {
            family: "cr613_layers"
        })
    ));
}

#[test]
fn four_seat_permutation_validator_rejects_duplicates_and_out_of_range() {
    let perms = canonical_four_seat_permutations();
    assert_eq!(perms.len(), 24);
    for &p in &perms {
        assert!(is_valid_four_seat_bijection(p));
    }

    assert!(!is_valid_four_seat_bijection([0, 0, 1, 2]));
    assert!(!is_valid_four_seat_bijection([0, 1, 2, 4]));

    assert!(matches!(
        verify_four_seat_permutation_parity(&[[0, 1, 1, 3]], [1, 2, 3, 4]),
        Err(CoverageGateError::InvalidPermutation { perm: [0, 1, 1, 3] })
    ));
}
