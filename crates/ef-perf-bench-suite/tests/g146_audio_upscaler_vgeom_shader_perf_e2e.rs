#![forbid(unsafe_code)]

use ef_perf_bench_suite::{
    BENCH_FRAME_BUDGET_60FPS_US, BENCH_FRAME_BUDGET_120FPS_US, DEFAULT_MAX_REGRESSION_BPS,
    HARD_MAX_REGRESSION_BPS, PerfBoundError, REGRESSION_BPS_SCALE, check_regression_gate_pure,
    clamp_regression_threshold_bps_pure, normalize_percentile_triple_pure,
    regression_delta_bps_pure, validate_percentile_triple_pure,
};

#[test]
fn percentile_triple_normalization_and_validation_are_monotonic() {
    let fixed = normalize_percentile_triple_pure(u64::MAX, 100, 0);
    assert!(fixed.is_monotonic());
    assert_eq!(fixed.p50_us, u64::MAX);
    assert_eq!(fixed.p95_us, u64::MAX);
    assert_eq!(fixed.p99_us, u64::MAX);

    assert!(validate_percentile_triple_pure(10, 5, 20).is_err());
    assert!(validate_percentile_triple_pure(10, 20, 15).is_err());
    assert!(validate_percentile_triple_pure(10, 10, 10).is_ok());

    const {
        assert!(BENCH_FRAME_BUDGET_120FPS_US < BENCH_FRAME_BUDGET_60FPS_US);
        assert!(DEFAULT_MAX_REGRESSION_BPS <= HARD_MAX_REGRESSION_BPS);
        assert!(REGRESSION_BPS_SCALE == 10_000);
    }
}

#[test]
fn regression_ratchet_is_overflow_safe_and_fails_closed() {
    assert_eq!(
        clamp_regression_threshold_bps_pure(u64::MAX),
        HARD_MAX_REGRESSION_BPS
    );
    assert_eq!(
        regression_delta_bps_pure(0, 100),
        Err(PerfBoundError::ZeroBaselineLatency)
    );
    assert_eq!(
        check_regression_gate_pure(0, 100, DEFAULT_MAX_REGRESSION_BPS),
        Err(PerfBoundError::ZeroBaselineLatency)
    );

    // Improvement or parity yields 0 bps regression.
    assert_eq!(regression_delta_bps_pure(u64::MAX, u64::MAX), Ok(0));
    assert_eq!(regression_delta_bps_pure(10_000, 8_000), Ok(0));

    // Extreme delta fits cleanly inside u128 without panic/wraparound.
    let extreme = regression_delta_bps_pure(1, u64::MAX).expect("u128 overflow-safe");
    assert!(extreme > u128::from(HARD_MAX_REGRESSION_BPS));
    assert_eq!(
        check_regression_gate_pure(1, u64::MAX, u64::MAX),
        Err(PerfBoundError::RegressionThresholdExceeded {
            regression_bps: extreme,
            max_regression_bps: HARD_MAX_REGRESSION_BPS,
        })
    );

    // Exact ceiling passes; 1 us over fails closed.
    assert_eq!(
        check_regression_gate_pure(10_000, 11_000, DEFAULT_MAX_REGRESSION_BPS),
        Ok(1_000)
    );
    assert!(check_regression_gate_pure(10_000, 11_001, DEFAULT_MAX_REGRESSION_BPS).is_err());
}
