//! G146 E2E coverage for `ef-mtg-corpus-verifier`: deterministic rule-family
//! coverage gate and 4-seat bijection parity checks.

#![forbid(unsafe_code)]

use ef_mtg_corpus_verifier::{
    CoverageGatePolicy, FULL_COVERAGE_BPS, compute_coverage_bps, is_valid_four_seat_bijection,
    run_corpus_coverage_and_permutation_gate,
};

#[test]
fn corpus_verifier_coverage_gate_and_bijections_hold() {
    assert_eq!(compute_coverage_bps(0, 0), 0);
    assert_eq!(compute_coverage_bps(10, 5), FULL_COVERAGE_BPS);
    assert!(is_valid_four_seat_bijection([3, 2, 1, 0]));
    assert!(!is_valid_four_seat_bijection([0, 0, 2, 3]));

    let a = run_corpus_coverage_and_permutation_gate(CoverageGatePolicy::default())
        .expect("gate report A");
    let b = run_corpus_coverage_and_permutation_gate(CoverageGatePolicy::default())
        .expect("gate report B");
    assert_eq!(a, b);
}
