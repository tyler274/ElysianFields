#![forbid(unsafe_code)]

use ef_mtg_scenario_dsl::{
    AssertionLedger, AssertionOutcome, MAX_SCENARIO_STEPS, MIN_SCENARIO_STEPS, ScenarioBoundsError,
    clamp_scenario_step_cap_pure, validate_monotonic_step_index_pure,
};

#[test]
fn scenario_step_cap_and_monotonic_index_bounds_fail_closed() {
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);
    assert_eq!(validate_monotonic_step_index_pure(Some(1), 2, 10), Ok(2));
    assert_eq!(
        validate_monotonic_step_index_pure(Some(2), 2, 10),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 2,
            candidate: 2
        })
    );
    assert_eq!(
        validate_monotonic_step_index_pure(Some(9), 10, 10),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: 10,
            cap: 10
        })
    );
}

#[test]
fn assertion_ledger_conserves_counts_and_rejects_overflow() {
    let mut ledger = AssertionLedger::default();
    ledger = ledger
        .record_checked(AssertionOutcome::Passed)
        .expect("pass");
    ledger = ledger
        .record_checked(AssertionOutcome::Failed)
        .expect("fail");
    assert!(ledger.is_conserved());
    assert_eq!(ledger.validate_conservation(), Ok(2));

    let mismatched = AssertionLedger {
        passed: 2,
        failed: 1,
        executed: 2,
    };
    assert_eq!(
        mismatched.validate_conservation(),
        Err(ScenarioBoundsError::AssertionCountMismatch {
            passed: 2,
            failed: 1,
            executed: 2
        })
    );

    let full = AssertionLedger {
        passed: u32::MAX,
        failed: 0,
        executed: u32::MAX,
    };
    assert_eq!(
        full.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
}
