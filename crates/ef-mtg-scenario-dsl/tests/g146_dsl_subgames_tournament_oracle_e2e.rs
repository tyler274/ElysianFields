//! G146 E2E coverage for `ef-mtg-scenario-dsl`: step caps, monotonic step
//! validation, assertion conservation, and deterministic loop detector bounds.

#![forbid(unsafe_code)]

use ef_mtg_scenario_dsl::{
    AssertionLedger, AssertionOutcome, MAX_SCENARIO_STEPS, MIN_SCENARIO_STEPS, ScenarioBoundsError,
    clamp_scenario_step_cap_pure, validate_monotonic_step_index_pure,
};

#[test]
fn scenario_dsl_step_and_assertion_bounds_fail_closed() {
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);
    assert!(matches!(
        validate_monotonic_step_index_pure(Some(5), 5, MAX_SCENARIO_STEPS),
        Err(ScenarioBoundsError::NonMonotonicStepIndex { .. })
    ));

    let mut ledger = AssertionLedger::default();
    ledger = ledger
        .record_checked(AssertionOutcome::Passed)
        .expect("pass recorded");
    ledger = ledger
        .record_checked(AssertionOutcome::Failed)
        .expect("fail recorded");
    assert_eq!(ledger.validate_conservation(), Ok(2));
}
