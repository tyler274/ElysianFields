//! G146.21 E2E QA suite for `ef-harness`:
//! - Trial count and timeout budget clamping, exact conservation, and exhaustion rejection

#![forbid(unsafe_code)]

use ef_harness::{
    HarnessBoundsError, HarnessTrialAccounting, MAX_HARNESS_TRIALS, MAX_TIMEOUT_BUDGET_MS,
    MIN_HARNESS_TRIALS, MIN_TIMEOUT_BUDGET_MS, TrialOutcomeKind, clamp_timeout_budget_ms_pure,
    clamp_trial_count_pure, tick_timeout_budget_pure,
};

#[test]
fn harness_trial_and_timeout_budgets_conserve_and_fail_closed() {
    assert_eq!(clamp_trial_count_pure(0, 10), MIN_HARNESS_TRIALS);
    assert_eq!(
        clamp_trial_count_pure(u32::MAX, u32::MAX),
        MAX_HARNESS_TRIALS
    );
    assert_eq!(clamp_timeout_budget_ms_pure(0), MIN_TIMEOUT_BUDGET_MS);
    assert_eq!(
        clamp_timeout_budget_ms_pure(u64::MAX),
        MAX_TIMEOUT_BUDGET_MS
    );

    assert!(matches!(
        HarnessTrialAccounting::new(0, 1_000),
        Err(HarnessBoundsError::InvalidTrialCount { count: 0 })
    ));
    assert!(matches!(
        HarnessTrialAccounting::new(1, 0),
        Err(HarnessBoundsError::InvalidTimeoutBudgetMs { timeout_ms: 0 })
    ));

    let mut acct = HarnessTrialAccounting::new(2, 500).expect("valid tracker");
    acct.record_trial(TrialOutcomeKind::Pass, 100)
        .expect("trial 1");
    acct.record_trial(TrialOutcomeKind::Skip, 150)
        .expect("trial 2");
    assert!(acct.is_conserved());
    assert_eq!(acct.executed(), 2);
    assert_eq!(acct.remaining_trials(), 0);
    assert_eq!(acct.remaining_ms(), 250);
    assert!(matches!(
        acct.record_trial(TrialOutcomeKind::Fail, 1),
        Err(HarnessBoundsError::TrialBudgetExhausted {
            executed: 2,
            total: 2
        })
    ));

    let (elapsed, rem, expired) = tick_timeout_budget_pure(100, 200, u64::MAX);
    assert_eq!(elapsed, 200);
    assert_eq!(rem, 0);
    assert!(expired);
}
