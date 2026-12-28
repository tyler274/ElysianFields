#![forbid(unsafe_code)]

use ef_commander_permutation_matrix::{
    BPS_SCALE, CoverageBpsError, MAX_PERMUTATION_BUDGET, assert_monotonic_coverage_pure,
    cartesian_product_saturating, clamp_permutation_budget_pure, coverage_bps_checked_pure,
    generate_t2_matrix, verify_t2_coverage,
};

#[test]
fn permutation_matrix_t2_generation_is_deterministic_and_complete() {
    let a = generate_t2_matrix();
    let b = generate_t2_matrix();
    assert_eq!(a, b);
    let cov = verify_t2_coverage(&a);
    assert_eq!(cov.unordered_coverage_bps, BPS_SCALE);
    assert_eq!(cov.ordered_coverage_bps, BPS_SCALE);
}

#[test]
fn permutation_coverage_and_budget_bounds_fail_closed() {
    assert_eq!(
        coverage_bps_checked_pure(0, 0),
        Err(CoverageBpsError::ZeroTotal)
    );
    assert_eq!(
        coverage_bps_checked_pure(11, 10),
        Err(CoverageBpsError::CoveredExceedsTotal {
            covered: 11,
            total: 10
        })
    );
    assert_eq!(coverage_bps_checked_pure(10, 10), Ok(BPS_SCALE));
    assert!(assert_monotonic_coverage_pure(5_000, 4_999).is_err());
    assert_eq!(cartesian_product_saturating(&[u64::MAX, 2]), u64::MAX);
    assert_eq!(
        clamp_permutation_budget_pure(u64::MAX, MAX_PERMUTATION_BUDGET),
        (MAX_PERMUTATION_BUDGET, true)
    );
}
