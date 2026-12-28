use ef_mtg_scenario_dsl::{
    AssertionLedger, AssertionOutcome, DEFAULT_SCENARIO_STEP_CAP, MAX_SCENARIO_STEPS,
    MIN_SCENARIO_STEPS, SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT, ScenarioBoundsError,
    clamp_scenario_step_cap_pure, validate_monotonic_step_index_pure,
};

#[test]
fn step_cap_and_monotonic_index_validation() {
    assert_eq!(SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);
    const { assert!(DEFAULT_SCENARIO_STEP_CAP >= MIN_SCENARIO_STEPS) };

    assert_eq!(validate_monotonic_step_index_pure(None, 0, 10), Ok(0));
    assert_eq!(validate_monotonic_step_index_pure(Some(0), 1, 10), Ok(1));
    assert_eq!(
        validate_monotonic_step_index_pure(Some(3), 3, 10),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 3,
            candidate: 3,
        })
    );
    assert_eq!(
        validate_monotonic_step_index_pure(Some(9), 10, 10),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: 10,
            cap: 10,
        })
    );
}

#[test]
fn assertion_ledger_conserves_and_fails_closed() {
    let mut ledger = AssertionLedger::default();
    ledger = ledger
        .record_checked(AssertionOutcome::Passed)
        .expect("passed assertion");
    ledger = ledger
        .record_checked(AssertionOutcome::Failed)
        .expect("failed assertion");
    assert_eq!(ledger.passed, 1);
    assert_eq!(ledger.failed, 1);
    assert_eq!(ledger.executed, 2);
    assert!(ledger.is_conserved());
    assert_eq!(ledger.validate_conservation(), Ok(2));

    let corrupt = AssertionLedger {
        passed: 2,
        failed: 1,
        executed: 2,
    };
    assert_eq!(
        corrupt.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::AssertionCountMismatch {
            passed: 2,
            failed: 1,
            executed: 2,
        })
    );

    let maxed = AssertionLedger {
        passed: u32::MAX,
        failed: 0,
        executed: u32::MAX,
    };
    assert_eq!(
        maxed.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
}
