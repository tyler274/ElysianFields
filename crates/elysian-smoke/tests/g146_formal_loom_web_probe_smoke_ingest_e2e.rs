//! G146 E2E coverage for `elysian-smoke`: probe count caps, latency budget
//! clamping, and exact pass/fail/skip outcome conservation.

#![forbid(unsafe_code)]

use elysian_smoke::{
    MAX_PROBE_LATENCY_BUDGET_MS, MAX_SMOKE_PROBES, SmokeBoundsError, SmokeOutcomeAccounting,
    SmokeProbeOutcome, clamp_probe_latency_budget_ms_pure, clamp_smoke_probe_cap_pure,
    validate_smoke_outcome_conservation_pure,
};

#[test]
fn smoke_probe_bounds_and_outcome_conservation_hold() {
    assert_eq!(clamp_smoke_probe_cap_pure(u32::MAX), MAX_SMOKE_PROBES);
    assert_eq!(
        clamp_probe_latency_budget_ms_pure(u32::MAX),
        MAX_PROBE_LATENCY_BUDGET_MS
    );

    let mut acc = SmokeOutcomeAccounting::default();
    acc = acc.record_pure(SmokeProbeOutcome::Passed).expect("pass");
    acc = acc.record_pure(SmokeProbeOutcome::Skipped).expect("skip");
    assert_eq!(acc.validate_conservation_pure(), Ok(2));
    assert!(matches!(
        validate_smoke_outcome_conservation_pure(1, 0, 1, 3),
        Err(SmokeBoundsError::OutcomeConservationMismatch { .. })
    ));
}
