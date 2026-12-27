//! Integration tests for QA soak tick clamping, exact pass/fail/crash outcome
//! conservation, and fail-closed zero-crash release gate checks.

use ef_qa_soak::{
    DEFAULT_SOAK_TICKS, MAX_SOAK_TICKS, MIN_SOAK_TICKS, SOAK_BPS_SCALE, SoakBoundsError,
    check_soak_outcome_conservation_pure, clamp_soak_ticks_pure, pass_rate_bps_pure,
    validate_soak_release_gate_pure, validate_soak_ticks_pure,
};

#[test]
fn soak_tick_clamping_and_validation_enforce_bounds() {
    assert_eq!(clamp_soak_ticks_pure(0), MIN_SOAK_TICKS);
    assert_eq!(
        clamp_soak_ticks_pure(DEFAULT_SOAK_TICKS),
        DEFAULT_SOAK_TICKS
    );
    assert_eq!(clamp_soak_ticks_pure(MAX_SOAK_TICKS + 50), MAX_SOAK_TICKS);

    assert_eq!(
        validate_soak_ticks_pure(0),
        Err(SoakBoundsError::ZeroSoakTicks {
            min: MIN_SOAK_TICKS,
        })
    );
    assert_eq!(
        validate_soak_ticks_pure(MAX_SOAK_TICKS + 1),
        Err(SoakBoundsError::SoakTicksTooLarge {
            ticks: MAX_SOAK_TICKS + 1,
            max: MAX_SOAK_TICKS,
        })
    );
    assert_eq!(
        validate_soak_ticks_pure(DEFAULT_SOAK_TICKS),
        Ok(DEFAULT_SOAK_TICKS)
    );
}

#[test]
fn soak_outcome_conservation_and_release_gate_fail_closed() {
    assert!(check_soak_outcome_conservation_pure(995, 4, 1, 1_000));
    assert!(!check_soak_outcome_conservation_pure(995, 4, 2, 1_000));
    assert!(!check_soak_outcome_conservation_pure(
        u64::MAX,
        1,
        0,
        u64::MAX
    ));

    assert_eq!(pass_rate_bps_pure(0, 0), 0);
    assert_eq!(pass_rate_bps_pure(750, 1_000), 7_500);
    assert_eq!(pass_rate_bps_pure(1_200, 1_000), SOAK_BPS_SCALE);

    assert_eq!(
        validate_soak_release_gate_pure(0, 0, 0, 0),
        Err(SoakBoundsError::ZeroSoakRuns)
    );
    assert_eq!(
        validate_soak_release_gate_pure(900, 50, 10, 1_000),
        Err(SoakBoundsError::OutcomeConservationMismatch {
            passed: 900,
            failed: 50,
            crashed: 10,
            total_runs: 1_000,
        })
    );
    assert_eq!(
        validate_soak_release_gate_pure(999, 0, 1, 1_000),
        Err(SoakBoundsError::CrashDetected { crashed: 1 })
    );
    assert_eq!(
        validate_soak_release_gate_pure(998, 2, 0, 1_000),
        Err(SoakBoundsError::FailuresDetected { failed: 2 })
    );

    let ok = validate_soak_release_gate_pure(1_000, 0, 0, 1_000).expect("clean soak passes");
    assert_eq!(ok.passed, 1_000);
    assert_eq!(ok.pass_rate_bps, SOAK_BPS_SCALE);
}
