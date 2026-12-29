//! G146.66 E2E tests for `ef-arena-gui-e2e`.
//!
//! Covers monotonic E2E step caps, assertion conservation checks, and harness
//! fail-closed rejection of invalid seat counts or zero payload limits.

#![forbid(unsafe_code)]

use ef_arena_gui_e2e::{
    E2eAssertionAccounting, E2eAssertionOutcome, E2eBoundsError, HarnessConfig, LoopbackPodHarness,
    MAX_E2E_STEPS, MIN_E2E_STEPS, advance_e2e_step_pure, clamp_e2e_step_cap_pure,
};

#[test]
fn gui_e2e_bounds_accounting_and_harness_validation_hold() {
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);
    assert_eq!(advance_e2e_step_pure(None, 0, 5), Ok(0));
    assert_eq!(
        advance_e2e_step_pure(Some(2), 1, 5),
        Err(E2eBoundsError::NonMonotonicStep { prev: 2, next: 1 })
    );

    let acct = E2eAssertionAccounting::default()
        .record_checked(E2eAssertionOutcome::Passed)
        .expect("passed")
        .record_checked(E2eAssertionOutcome::Skipped)
        .expect("skipped");
    assert_eq!(acct.validate_conservation_pure(), Ok(2));

    let mut bad_seats = HarnessConfig::four_humans(1);
    bad_seats.human_seats = 9;
    assert!(LoopbackPodHarness::start(bad_seats).is_err());

    let mut zero_cap = HarnessConfig::four_humans(1);
    zero_cap.max_payload_bytes = 0;
    assert!(LoopbackPodHarness::start(zero_cap).is_err());
}
