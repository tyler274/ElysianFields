#![forbid(unsafe_code)]

use ef_commander_permutation_matrix::{
    BPS_SCALE, CoverageBpsError, MAX_PERMUTATION_BUDGET, cartesian_product_saturating,
    clamp_permutation_budget_pure, coverage_bps_checked_pure,
    run_commander_permutation_matrix_showcase,
};

#[test]
fn g144_permutation_budget_coverage_and_showcase_determinism() {
    assert_eq!(clamp_permutation_budget_pure(50, 100), (50, false));
    assert_eq!(
        clamp_permutation_budget_pure(u64::MAX, u64::MAX),
        (MAX_PERMUTATION_BUDGET, true)
    );
    assert_eq!(cartesian_product_saturating(&[u64::MAX, 2]), u64::MAX);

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

    let r1 = run_commander_permutation_matrix_showcase();
    let r2 = run_commander_permutation_matrix_showcase();
    assert_eq!(r1.report_digest_hex, r2.report_digest_hex);
}
