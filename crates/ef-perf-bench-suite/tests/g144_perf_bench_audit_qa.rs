#![forbid(unsafe_code)]

use ef_perf_bench_suite::{
    DigestBuilder, HARD_MAX_REGRESSION_BPS, PerfBoundError, check_regression_gate_pure,
    clamp_regression_threshold_bps_pure, compute_metric_from_samples,
    normalize_percentile_triple_pure, regression_delta_bps_pure, validate_percentile_triple_pure,
};

#[test]
fn percentile_ordering_and_regression_gates_fail_closed_at_extremes() {
    assert!(validate_percentile_triple_pure(10, 9, 20).is_err());
    assert!(validate_percentile_triple_pure(10, 20, 19).is_err());
    let norm = normalize_percentile_triple_pure(50, 10, 5);
    assert!(norm.is_monotonic());
    assert_eq!(norm.p50_us, 50);
    assert_eq!(norm.p95_us, 50);
    assert_eq!(norm.p99_us, 50);

    assert_eq!(
        clamp_regression_threshold_bps_pure(u64::MAX),
        HARD_MAX_REGRESSION_BPS
    );
    assert_eq!(
        regression_delta_bps_pure(0, 100),
        Err(PerfBoundError::ZeroBaselineLatency)
    );
    assert_eq!(regression_delta_bps_pure(100, 90), Ok(0));
    assert_eq!(regression_delta_bps_pure(100, 110), Ok(1_000));
    assert!(check_regression_gate_pure(100, 111, 1_000).is_err());
    assert_eq!(check_regression_gate_pure(100, 110, 1_000), Ok(1_000));
}

#[test]
fn metric_computation_rejects_empty_and_non_finite_samples() {
    assert!(compute_metric_from_samples("empty", &[], 0).is_err());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.001] {
        assert!(compute_metric_from_samples("bad", &[1.0, bad], 0).is_err());
    }
    let zero_metric = compute_metric_from_samples("zero", &[0.0, 0.0], 7).expect("zero ok");
    assert!(zero_metric.ops_per_sec.is_finite());
    assert_eq!(zero_metric.ops_per_sec, 0.0);

    let mut d1 = DigestBuilder::new();
    d1.write_quantized_f64(f64::NAN);
    let mut d2 = DigestBuilder::new();
    d2.write_quantized_f64(f64::INFINITY);
    assert_eq!(d1.finish(), d2.finish());
}
