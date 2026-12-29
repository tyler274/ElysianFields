use ef_perf_bench_suite::{
    BENCH_FRAME_BUDGET_60FPS_US, BENCH_FRAME_BUDGET_120FPS_US, DEFAULT_MAX_REGRESSION_BPS,
    FRAME_BUDGET_60FPS_US, FRAME_BUDGET_120FPS_US, HARD_MAX_REGRESSION_BPS, PerfBoundError,
    check_regression_gate_pure, clamp_regression_threshold_bps_pure,
    normalize_percentile_triple_pure, regression_delta_bps_pure, validate_percentile_triple_pure,
};

#[test]
fn percentile_triple_validation_and_normalization() {
    assert_eq!(BENCH_FRAME_BUDGET_60FPS_US, FRAME_BUDGET_60FPS_US);
    assert_eq!(BENCH_FRAME_BUDGET_120FPS_US, FRAME_BUDGET_120FPS_US);

    let ok = validate_percentile_triple_pure(100, 200, 300).expect("monotonic");
    assert!(ok.is_monotonic());

    assert_eq!(
        validate_percentile_triple_pure(250, 200, 300),
        Err(PerfBoundError::NonMonotonicPercentiles {
            p50_us: 250,
            p95_us: 200,
            p99_us: 300,
        })
    );
    assert_eq!(
        validate_percentile_triple_pure(100, 400, 300),
        Err(PerfBoundError::NonMonotonicPercentiles {
            p50_us: 100,
            p95_us: 400,
            p99_us: 300,
        })
    );

    let repaired = normalize_percentile_triple_pure(500, 200, 100);
    assert_eq!(repaired.p50_us, 500);
    assert_eq!(repaired.p95_us, 500);
    assert_eq!(repaired.p99_us, 500);
    assert!(repaired.is_monotonic());
}

#[test]
fn regression_bps_delta_is_overflow_safe_and_handles_zero_baseline() {
    assert_eq!(
        regression_delta_bps_pure(0, 100),
        Err(PerfBoundError::ZeroBaselineLatency)
    );
    assert_eq!(regression_delta_bps_pure(1_000, 900), Ok(0));
    assert_eq!(regression_delta_bps_pure(1_000, 1_000), Ok(0));
    assert_eq!(regression_delta_bps_pure(1_000, 1_100), Ok(1_000));
    // Extreme u64 values must not overflow u128 intermediate math.
    let extreme = regression_delta_bps_pure(1, u64::MAX).expect("overflow-safe");
    assert_eq!(extreme, u128::from(u64::MAX - 1) * 10_000);
}

#[test]
fn regression_threshold_gate_fails_closed() {
    assert_eq!(
        clamp_regression_threshold_bps_pure(u64::MAX),
        HARD_MAX_REGRESSION_BPS
    );
    assert_eq!(
        check_regression_gate_pure(1_000, 1_050, DEFAULT_MAX_REGRESSION_BPS),
        Ok(500)
    );
    assert_eq!(
        check_regression_gate_pure(1_000, 1_101, DEFAULT_MAX_REGRESSION_BPS),
        Err(PerfBoundError::RegressionThresholdExceeded {
            regression_bps: 1_010,
            max_regression_bps: DEFAULT_MAX_REGRESSION_BPS,
        })
    );
}
