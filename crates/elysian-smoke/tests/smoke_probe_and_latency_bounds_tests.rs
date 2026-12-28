//! Integration tests for smoke probe-count caps, pass/fail/skip outcome
//! conservation, and per-probe latency ms budgets in `elysian-smoke`.

use elysian_smoke::{
    DEFAULT_PROBE_LATENCY_BUDGET_MS, DEFAULT_SMOKE_PROBE_CAP, MAX_PROBE_LATENCY_BUDGET_MS,
    MAX_SMOKE_PROBES, MIN_PROBE_LATENCY_BUDGET_MS, SMOKE_BOUNDS_KANI_HARNESS_COUNT,
    SmokeBoundsError, SmokeOutcomeAccounting, SmokeProbeOutcome, check_probe_latency_ms_pure,
    clamp_probe_latency_budget_ms_pure, clamp_smoke_probe_cap_pure,
    validate_smoke_outcome_conservation_pure, validate_smoke_probe_count_pure,
};

#[test]
fn probe_caps_and_latency_budgets_enforce_bounds() {
    assert_eq!(SMOKE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_smoke_probe_cap_pure(0), 1);
    assert_eq!(
        clamp_smoke_probe_cap_pure(DEFAULT_SMOKE_PROBE_CAP),
        DEFAULT_SMOKE_PROBE_CAP
    );
    assert_eq!(clamp_smoke_probe_cap_pure(u32::MAX), MAX_SMOKE_PROBES);

    assert_eq!(
        validate_smoke_probe_count_pure(0, DEFAULT_SMOKE_PROBE_CAP),
        Err(SmokeBoundsError::ZeroProbes)
    );
    assert_eq!(validate_smoke_probe_count_pure(10, 10), Ok(10));
    assert_eq!(
        validate_smoke_probe_count_pure(11, 10),
        Err(SmokeBoundsError::ProbeCountExceeded { count: 11, cap: 10 })
    );

    assert_eq!(
        clamp_probe_latency_budget_ms_pure(0),
        MIN_PROBE_LATENCY_BUDGET_MS
    );
    assert_eq!(
        clamp_probe_latency_budget_ms_pure(DEFAULT_PROBE_LATENCY_BUDGET_MS),
        DEFAULT_PROBE_LATENCY_BUDGET_MS
    );
    assert_eq!(
        clamp_probe_latency_budget_ms_pure(u32::MAX),
        MAX_PROBE_LATENCY_BUDGET_MS
    );
    assert_eq!(check_probe_latency_ms_pure(2_000, 2_000), Ok(2_000));
    assert_eq!(
        check_probe_latency_ms_pure(2_001, 2_000),
        Err(SmokeBoundsError::ProbeLatencyExceeded {
            latency_ms: 2_001,
            budget_ms: 2_000,
        })
    );
}

#[test]
fn smoke_outcome_accounting_conserves_exact_totals() {
    let mut acct = SmokeOutcomeAccounting::default();
    assert!(acct.is_conserved());
    acct = acct
        .record_pure(SmokeProbeOutcome::Passed)
        .expect("passed fits");
    acct = acct
        .record_pure(SmokeProbeOutcome::Failed)
        .expect("failed fits");
    acct = acct
        .record_pure(SmokeProbeOutcome::Skipped)
        .expect("skipped fits");

    assert!(acct.is_conserved());
    assert_eq!(acct.passed, 1);
    assert_eq!(acct.failed, 1);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.total, 3);
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    assert_eq!(
        validate_smoke_outcome_conservation_pure(u32::MAX, 1, 0, 0),
        Err(SmokeBoundsError::OutcomeConservationMismatch {
            passed: u32::MAX,
            failed: 1,
            skipped: 0,
            total: 0,
        })
    );

    let full = SmokeOutcomeAccounting {
        passed: u32::MAX,
        failed: 0,
        skipped: 0,
        total: u32::MAX,
    };
    assert_eq!(
        full.record_pure(SmokeProbeOutcome::Passed),
        Err(SmokeBoundsError::CounterOverflow)
    );
}
