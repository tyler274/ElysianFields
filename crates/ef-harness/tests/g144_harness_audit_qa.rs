#![forbid(unsafe_code)]

use ef_harness::{
    HarnessBoundsError, HarnessTrialAccounting, MAX_HARNESS_TRIALS, MAX_TIMEOUT_BUDGET_MS,
    MIN_HARNESS_TRIALS, MIN_TIMEOUT_BUDGET_MS, TrialOutcomeKind, clamp_timeout_budget_ms_pure,
    clamp_trial_count_pure, step_trial_accounting_pure, tick_timeout_budget_pure,
};

#[test]
fn harness_trial_and_timeout_bounds_fail_closed_and_conserve_counts() {
    assert_eq!(clamp_trial_count_pure(0, 100), MIN_HARNESS_TRIALS);
    assert_eq!(clamp_trial_count_pure(u32::MAX, 0), MIN_HARNESS_TRIALS);
    assert_eq!(
        clamp_trial_count_pure(u32::MAX, u32::MAX),
        MAX_HARNESS_TRIALS
    );
    assert_eq!(clamp_timeout_budget_ms_pure(0), MIN_TIMEOUT_BUDGET_MS);
    assert_eq!(
        clamp_timeout_budget_ms_pure(u64::MAX),
        MAX_TIMEOUT_BUDGET_MS
    );

    assert_eq!(
        HarnessTrialAccounting::new(0, MIN_TIMEOUT_BUDGET_MS),
        Err(HarnessBoundsError::InvalidTrialCount { count: 0 })
    );
    assert_eq!(
        HarnessTrialAccounting::new(1, MIN_TIMEOUT_BUDGET_MS - 1),
        Err(HarnessBoundsError::InvalidTimeoutBudgetMs {
            timeout_ms: MIN_TIMEOUT_BUDGET_MS - 1,
        })
    );

    let (p, f, s, ok) = step_trial_accounting_pure(1, 0, 0, 1, TrialOutcomeKind::Pass);
    assert!(!ok);
    assert_eq!((p, f, s), (1, 0, 0));

    let (elapsed, remaining, expired) = tick_timeout_budget_pure(90, 100, u64::MAX);
    assert_eq!(elapsed, 100);
    assert_eq!(remaining, 0);
    assert!(expired);
    assert_eq!(elapsed + remaining, 100);
}
