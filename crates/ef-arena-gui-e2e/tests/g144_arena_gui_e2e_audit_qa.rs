//! G144 audit QA tests for `ef-arena-gui-e2e` covering step-cap clamping,
//! strict monotonic step progression, assertion conservation, and invalid
//! harness config rejection.

#![forbid(unsafe_code)]

use ef_arena_gui_e2e::{
    E2eAssertionAccounting, E2eAssertionOutcome, E2eBoundsError, HarnessConfig, LoopbackPodHarness,
    MAX_E2E_STEPS, MIN_E2E_STEPS, advance_e2e_step_pure, clamp_e2e_step_cap_pure,
};

#[test]
fn e2e_step_bounds_and_assertion_accounting_fail_closed() {
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);

    assert_eq!(advance_e2e_step_pure(None, 0, 4), Ok(0));
    assert_eq!(advance_e2e_step_pure(Some(0), 2, 4), Ok(2));
    assert_eq!(
        advance_e2e_step_pure(Some(2), 2, 4),
        Err(E2eBoundsError::NonMonotonicStep { prev: 2, next: 2 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(2), 4, 4),
        Err(E2eBoundsError::StepCapExhausted { step: 4, cap: 4 })
    );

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
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    let bad = E2eAssertionAccounting {
        passed: 1,
        failed: 1,
        skipped: 0,
        total: 3,
    };
    assert!(matches!(
        bad.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::AssertionConservationMismatch { sum: 2, total: 3 })
    ));
}

#[test]
fn harness_rejects_invalid_human_seat_counts_and_zero_payload_cap() {
    let mut cfg = HarnessConfig::four_humans(42);
    cfg.human_seats = 0;
    assert!(LoopbackPodHarness::start(cfg).is_err());

    let mut cfg_big = HarnessConfig::four_humans(42);
    cfg_big.human_seats = 5;
    assert!(LoopbackPodHarness::start(cfg_big).is_err());

    let mut cfg_zero_payload = HarnessConfig::four_humans(42);
    cfg_zero_payload.max_payload_bytes = 0;
    assert!(LoopbackPodHarness::start(cfg_zero_payload).is_err());
}
