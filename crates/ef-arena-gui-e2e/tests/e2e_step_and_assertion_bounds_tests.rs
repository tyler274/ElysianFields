use ef_arena_gui_e2e::{
    DEFAULT_E2E_STEP_CAP, E2E_BOUNDS_KANI_HARNESS_COUNT, E2eAssertionAccounting,
    E2eAssertionOutcome, E2eBoundsError, MAX_E2E_STEPS, MIN_E2E_STEPS, advance_e2e_step_pure,
    clamp_e2e_step_cap_pure,
};

#[test]
fn step_cap_and_monotonic_progression_enforced() {
    assert_eq!(E2E_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);
    assert_eq!(advance_e2e_step_pure(None, 0, DEFAULT_E2E_STEP_CAP), Ok(0));
    assert_eq!(
        advance_e2e_step_pure(Some(0), 1, DEFAULT_E2E_STEP_CAP),
        Ok(1)
    );
    assert_eq!(
        advance_e2e_step_pure(Some(5), 5, 16),
        Err(E2eBoundsError::NonMonotonicStep { prev: 5, next: 5 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(15), 16, 16),
        Err(E2eBoundsError::StepCapExhausted { step: 16, cap: 16 })
    );
}

#[test]
fn assertion_accounting_conserves_and_fails_closed() {
    let mut acct = E2eAssertionAccounting::default();
    acct = acct
        .record_checked(E2eAssertionOutcome::Passed)
        .expect("passed");
    acct = acct
        .record_checked(E2eAssertionOutcome::Failed)
        .expect("failed");
    acct = acct
        .record_checked(E2eAssertionOutcome::Skipped)
        .expect("skipped");
    assert_eq!(acct.passed, 1);
    assert_eq!(acct.failed, 1);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.total, 3);
    assert!(acct.is_conserved());
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    let corrupt = E2eAssertionAccounting {
        passed: 2,
        failed: 1,
        skipped: 0,
        total: 2,
    };
    assert_eq!(
        corrupt.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::AssertionConservationMismatch { sum: 3, total: 2 })
    );

    let maxed = E2eAssertionAccounting {
        passed: u64::MAX,
        failed: 0,
        skipped: 0,
        total: u64::MAX,
    };
    assert_eq!(
        maxed.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::CounterOverflow)
    );
}
