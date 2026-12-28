#![forbid(unsafe_code)]
//! Audit QA tests for `ef-diff-triad-harness` parity accounting bounds,
//! zero-budget fail-closed guards, and mismatch rate ceilings.

use ef_diff_triad_harness::{
    MAX_TRIAD_COMPARISON_BUDGET, TRIAD_BPS_SCALE, TriadDiffBoundsError, TriadDomainKind,
    check_triad_parity_accounting_pure, clamp_mismatch_threshold_bps_pure,
    evaluate_domain_checks_strict, evaluate_triad_parity_pure, mismatch_rate_bps_pure,
};

#[test]
fn triad_parity_accounting_and_zero_budget_fail_closed() {
    assert!(!check_triad_parity_accounting_pure(0, 0, 0, 0));
    assert!(!check_triad_parity_accounting_pure(
        u64::MAX,
        1,
        u64::MAX,
        u64::MAX
    ));
    assert_eq!(mismatch_rate_bps_pure(5, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(999, 10), TRIAD_BPS_SCALE);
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
        evaluate_triad_parity_pure(TriadDomainKind::GuiA11y, 10, 0, 10, 5, 0),
        Err(TriadDiffBoundsError::BudgetExceeded { .. })
    ));
    assert!(matches!(
        evaluate_triad_parity_pure(TriadDomainKind::Render, 4, 2, 5, 10, 0),
        Err(TriadDiffBoundsError::AccountingMismatch { .. })
    ));
    assert!(matches!(
        evaluate_domain_checks_strict(TriadDomainKind::Gameplay, 9, 10, 100),
        Err(TriadDiffBoundsError::MismatchRateExceeded { .. })
    ));
    let ok =
        evaluate_domain_checks_strict(TriadDomainKind::GuiA11y, 10, 10, 100).expect("strict ok");
    assert_eq!(ok.mismatch_rate_bps, 0);
    assert_eq!(ok.matched + ok.mismatched, ok.compared);
}
