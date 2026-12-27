use ef_harness::{
    DEFAULT_TRIAL_RETRY_CAP, HarnessBoundsError, HarnessTrialAccounting, MAX_HARNESS_TRIALS,
    MAX_TIMEOUT_BUDGET_MS, MIN_HARNESS_TRIALS, MIN_TIMEOUT_BUDGET_MS, TrialOutcomeKind,
    clamp_timeout_budget_ms_pure, clamp_trial_count_pure,
};

#[test]
fn trial_count_clamping_and_exact_pass_fail_skip_conservation() {
    assert_eq!(clamp_trial_count_pure(0, 100), MIN_HARNESS_TRIALS);
    assert_eq!(clamp_trial_count_pure(500, 100), 100);
    assert_eq!(
        clamp_trial_count_pure(u32::MAX, u32::MAX),
        MAX_HARNESS_TRIALS
    );
    const {
        assert!(DEFAULT_TRIAL_RETRY_CAP >= 1);
    }

    assert_eq!(
        HarnessTrialAccounting::new(0, 1_000),
        Err(HarnessBoundsError::InvalidTrialCount { count: 0 })
    );
    assert_eq!(
        HarnessTrialAccounting::new(MAX_HARNESS_TRIALS + 1, 1_000),
        Err(HarnessBoundsError::InvalidTrialCount {
            count: MAX_HARNESS_TRIALS + 1
        })
    );

    let mut acct = HarnessTrialAccounting::new(3, 1_000).expect("valid accounting");
    acct.record_trial(TrialOutcomeKind::Pass, 120)
        .expect("pass");
    acct.record_trial(TrialOutcomeKind::Fail, 180)
        .expect("fail");
    acct.record_trial(TrialOutcomeKind::Skip, 50).expect("skip");

    assert_eq!(acct.passed(), 1);
    assert_eq!(acct.failed(), 1);
    assert_eq!(acct.skipped(), 1);
    assert_eq!(acct.executed(), 3);
    assert_eq!(acct.remaining_trials(), 0);
    assert_eq!(acct.elapsed_ms(), 350);
    assert_eq!(acct.remaining_ms(), 650);
    assert!(acct.is_conserved());

    assert_eq!(
        acct.record_trial(TrialOutcomeKind::Pass, 10),
        Err(HarnessBoundsError::TrialBudgetExhausted {
            executed: 3,
            total: 3
        })
    );
}

#[test]
fn timeout_budget_clamping_and_fail_closed_exhaustion() {
    assert_eq!(clamp_timeout_budget_ms_pure(0), MIN_TIMEOUT_BUDGET_MS);
    assert_eq!(
        clamp_timeout_budget_ms_pure(u64::MAX),
        MAX_TIMEOUT_BUDGET_MS
    );

    assert_eq!(
        HarnessTrialAccounting::new(5, 50),
        Err(HarnessBoundsError::InvalidTimeoutBudgetMs { timeout_ms: 50 })
    );
    assert_eq!(
        HarnessTrialAccounting::new(5, MAX_TIMEOUT_BUDGET_MS + 1),
        Err(HarnessBoundsError::InvalidTimeoutBudgetMs {
            timeout_ms: MAX_TIMEOUT_BUDGET_MS + 1
        })
    );

    let mut acct = HarnessTrialAccounting::new(5, 500).expect("valid accounting");
    acct.record_trial(TrialOutcomeKind::Pass, 900)
        .expect("clamps to timeout ceiling");
    assert_eq!(acct.elapsed_ms(), 500);
    assert_eq!(acct.remaining_ms(), 0);
    assert!(acct.is_conserved());

    assert_eq!(
        acct.record_trial(TrialOutcomeKind::Pass, 1),
        Err(HarnessBoundsError::TimeoutBudgetExhausted {
            elapsed_ms: 500,
            timeout_ms: 500
        })
    );
}
