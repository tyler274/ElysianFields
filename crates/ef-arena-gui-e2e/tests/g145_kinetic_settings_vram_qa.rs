//! G145.8 QA suite for `ef-arena-gui-e2e`:
//! - Pure-integer E2E step cap clamping and strict monotonic progression
//! - Exact assertion conservation (`passed + failed + skipped == total`)
//! - `HarnessConfig` deterministic seat clamping invariants

#![forbid(unsafe_code)]

use ef_arena_gui_e2e::{
    E2eAssertionAccounting, E2eAssertionOutcome, E2eBoundsError, HarnessConfig, MAX_E2E_STEPS,
    MIN_E2E_STEPS, advance_e2e_step_pure, clamp_e2e_step_cap_pure,
};

#[test]
fn e2e_step_caps_and_assertion_conservation_fail_closed() {
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);
    assert_eq!(advance_e2e_step_pure(None, 0, 8), Ok(0));
    assert_eq!(
        advance_e2e_step_pure(Some(3), 3, 8),
        Err(E2eBoundsError::NonMonotonicStep { prev: 3, next: 3 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(7), 8, 8),
        Err(E2eBoundsError::StepCapExhausted { step: 8, cap: 8 })
    );

    let mut acct = E2eAssertionAccounting::default();
    acct = acct
        .record_checked(E2eAssertionOutcome::Passed)
        .expect("pass");
    acct = acct
        .record_checked(E2eAssertionOutcome::Failed)
        .expect("fail");
    acct = acct
        .record_checked(E2eAssertionOutcome::Skipped)
        .expect("skip");
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    let tampered = E2eAssertionAccounting {
        passed: 2,
        failed: 1,
        skipped: 0,
        total: 4,
    };
    assert!(matches!(
        tampered.validate_conservation_pure(),
        Err(E2eBoundsError::AssertionConservationMismatch { sum: 3, total: 4 })
    ));

    let max_acct = E2eAssertionAccounting {
        passed: u64::MAX,
        failed: 0,
        skipped: 0,
        total: u64::MAX,
    };
    assert_eq!(
        max_acct.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::CounterOverflow)
    );
}

#[test]
fn harness_config_clamps_human_seats_and_stays_pure_ascii() {
    let four = HarnessConfig::four_humans(42);
    assert_eq!(four.human_seats, 4);
    assert_eq!(four.fill_bots_to, None);
    assert!(four.pod_id.is_ascii());
    assert!(four.names.iter().all(|n| n.is_ascii()));

    let clamped_low = HarnessConfig::mixed(7, 0);
    assert_eq!(clamped_low.human_seats, 1);
    assert_eq!(clamped_low.fill_bots_to, Some(4));

    let clamped_high = HarnessConfig::mixed(7, 99);
    assert_eq!(clamped_high.human_seats, 4);
    assert_eq!(clamped_high.fill_bots_to, Some(4));

    let solo = HarnessConfig::one_human_three_bots(9);
    assert_eq!(solo.human_seats, 1);
    assert_eq!(solo.fill_bots_to, Some(4));
}
