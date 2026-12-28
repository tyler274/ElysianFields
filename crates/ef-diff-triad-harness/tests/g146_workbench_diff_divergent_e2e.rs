//! G146.54 E2E QA suite for `ef-diff-triad-harness`:
//! - Strict parity accounting rejects zero budgets, overflow, and mismatches
//! - Mismatch rate BPS clamping under extremes

#![forbid(unsafe_code)]

use ef_diff_triad_harness::{
    MAX_TRIAD_COMPARISON_BUDGET, TRIAD_BPS_SCALE, TriadDiffBoundsError, TriadDomainKind,
    clamp_mismatch_threshold_bps_pure, evaluate_domain_checks_strict, evaluate_triad_parity_pure,
    mismatch_rate_bps_pure,
};

#[test]
fn triad_parity_bounds_fail_closed_under_extreme_inputs() {
    assert_eq!(mismatch_rate_bps_pure(10, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(u64::MAX, 10), TRIAD_BPS_SCALE);
    assert_eq!(clamp_mismatch_threshold_bps_pure(u16::MAX), TRIAD_BPS_SCALE);

    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Render, 0, 0, 0, 0, 0),
        Err(TriadDiffBoundsError::ZeroBudget)
    );
    assert!(matches!(
        evaluate_triad_parity_pure(
            TriadDomainKind::Gameplay,
            0,
            0,
            0,
            MAX_TRIAD_COMPARISON_BUDGET + 1,
            0
        ),
        Err(TriadDiffBoundsError::BudgetTooLarge { .. })
    ));
    assert!(matches!(
        evaluate_triad_parity_pure(TriadDomainKind::GuiA11y, u64::MAX, 1, u64::MAX, u64::MAX, 0),
        Err(TriadDiffBoundsError::BudgetTooLarge { .. })
            | Err(TriadDiffBoundsError::AccountingMismatch { .. })
    ));
    let ok =
        evaluate_domain_checks_strict(TriadDomainKind::Gameplay, 8, 8, 100).expect("strict ok");
    assert_eq!(ok.mismatch_rate_bps, 0);
}
