//! G144.44 QA audit suite for `ef-mtg-corpus-verifier`:
//! - Exact integer coverage BPS bounds and missing-family / unresolved-violation gating
//! - 4-seat permutation bijection check and order-invariant canonical bag digest parity
//! - Full offline CR corner-case corpus gate determinism

#![forbid(unsafe_code)]

use ef_mtg_corpus_verifier::{
    CoverageGateError, CoverageGatePolicy, FULL_COVERAGE_BPS, RuleFamily,
    canonical_four_seat_permutations, compute_coverage_bps, evaluate_coverage_gate,
    is_valid_four_seat_bijection, run_corpus_coverage_and_permutation_gate,
    verify_four_seat_permutation_parity,
};

#[test]
fn coverage_bps_and_four_seat_permutation_guards_fail_closed() {
    assert_eq!(compute_coverage_bps(0, 0), 0);
    assert_eq!(compute_coverage_bps(0, 5), 0);
    assert_eq!(compute_coverage_bps(5, 5), FULL_COVERAGE_BPS);
    assert_eq!(compute_coverage_bps(99, 5), FULL_COVERAGE_BPS);
    assert_eq!(compute_coverage_bps(3, 5), 6_000);

    assert!(is_valid_four_seat_bijection([3, 1, 0, 2]));
    assert!(!is_valid_four_seat_bijection([0, 0, 1, 2]));
    assert!(!is_valid_four_seat_bijection([0, 1, 2, 4]));

    let bad_perm = verify_four_seat_permutation_parity(&[[0, 1, 1, 3]], [1, 2, 3, 4]);
    assert!(matches!(
        bad_perm,
        Err(CoverageGateError::InvalidPermutation { .. })
    ));

    let perms = canonical_four_seat_permutations();
    assert_eq!(perms.len(), 24);
    let parity = verify_four_seat_permutation_parity(&perms, [10, 20, 30, 40]).expect("parity ok");
    assert_eq!(parity.permutations_checked, 24);
    assert!(parity.all_bijections_valid);
    assert!(parity.all_digests_matched);
    assert_eq!(parity.canonical_bag_digest_hex.len(), 16);
}

#[test]
fn full_corpus_gate_is_deterministic_and_rejects_unresolved_violations() {
    let policy = CoverageGatePolicy::default();
    let rep_a = run_corpus_coverage_and_permutation_gate(policy).expect("gate a");
    let rep_b = run_corpus_coverage_and_permutation_gate(policy).expect("gate b");
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.coverage.coverage_bps, FULL_COVERAGE_BPS);
    assert_eq!(rep_a.coverage.covered_families.len(), RuleFamily::ALL.len());

    let mut with_violation = rep_a.coverage;
    with_violation.unresolved_violations = 1;
    assert!(matches!(
        evaluate_coverage_gate(&with_violation, policy),
        Err(CoverageGateError::UnresolvedViolations { count: 1 })
    ));

    with_violation.unresolved_violations = 0;
    let _ = with_violation
        .covered_families
        .remove(&RuleFamily::Cr613Layers);
    assert!(matches!(
        evaluate_coverage_gate(&with_violation, policy),
        Err(CoverageGateError::MissingRuleFamily {
            family: "cr613_layers"
        })
    ));
}
