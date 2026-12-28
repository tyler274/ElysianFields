//! Integration tests for bounded triad engine parity accounting, mismatch-rate
//! basis points, and fail-closed zero-budget guards.

use ef_diff_triad_harness::{
    MAX_TRIAD_COMPARISON_BUDGET, TRIAD_BPS_SCALE, TriadDiffBoundsError, TriadDomainKind,
    check_triad_parity_accounting_pure, clamp_mismatch_threshold_bps_pure,
    evaluate_domain_checks_strict, evaluate_triad_parity_pure, mismatch_rate_bps_pure,
};

#[test]
fn parity_accounting_enforces_budget_conservation_and_zero_budget_guard() {
    assert!(!check_triad_parity_accounting_pure(0, 0, 0, 0));
    assert!(!check_triad_parity_accounting_pure(5, 0, 5, 4));
    assert!(!check_triad_parity_accounting_pure(4, 2, 5, 10));
    assert!(!check_triad_parity_accounting_pure(
        u64::MAX,
        1,
        u64::MAX,
        u64::MAX
    ));
    assert!(check_triad_parity_accounting_pure(8, 2, 10, 10));

    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Render, 0, 0, 0, 0, 0),
        Err(TriadDiffBoundsError::ZeroBudget)
    );
    assert_eq!(
        evaluate_triad_parity_pure(
            TriadDomainKind::Render,
            0,
            0,
            0,
            MAX_TRIAD_COMPARISON_BUDGET + 1,
            0
        ),
        Err(TriadDiffBoundsError::BudgetTooLarge {
            budget: MAX_TRIAD_COMPARISON_BUDGET + 1,
            max: MAX_TRIAD_COMPARISON_BUDGET,
        })
    );
    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 10, 1, 11, 10, 1_000),
        Err(TriadDiffBoundsError::BudgetExceeded {
            compared: 11,
            budget: 10,
        })
    );
    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::GuiA11y, 7, 1, 9, 10, 5_000),
        Err(TriadDiffBoundsError::AccountingMismatch {
            matched: 7,
            mismatched: 1,
            compared: 9,
        })
    );
}

#[test]
fn mismatch_rate_bps_and_strict_domain_check_behave_exactly() {
    assert_eq!(mismatch_rate_bps_pure(0, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(5, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(0, 100), 0);
    assert_eq!(mismatch_rate_bps_pure(1, 4), 2_500);
    assert_eq!(mismatch_rate_bps_pure(12, 10), TRIAD_BPS_SCALE);
    assert_eq!(clamp_mismatch_threshold_bps_pure(20_000), TRIAD_BPS_SCALE);

    let ok = evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 19, 1, 20, 100, 500)
        .expect("5% mismatch fits 500 bps threshold");
    assert_eq!(ok.mismatch_rate_bps, 500);

    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 19, 1, 20, 100, 499),
        Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps: 500,
            threshold_bps: 499,
        })
    );

    assert!(evaluate_domain_checks_strict(TriadDomainKind::Render, 4, 4, 16).is_ok());
    assert!(matches!(
        evaluate_domain_checks_strict(TriadDomainKind::Render, 3, 4, 16),
        Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps: 2_500,
            threshold_bps: 0,
        })
    ));
}
