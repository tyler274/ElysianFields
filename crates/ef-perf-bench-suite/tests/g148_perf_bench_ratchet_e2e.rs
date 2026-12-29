//! Clean-room E2E tests for deterministic perf snapshot JSON serialization
//! and regression ratchet bounds in `ef-perf-bench-suite`.

#![forbid(unsafe_code)]

use ef_perf_bench_suite::{
    DigestBuilder, HARD_MAX_REGRESSION_BPS, PerfBoundError, check_regression_gate_pure,
    clamp_regression_threshold_bps_pure, compute_metric_from_samples,
    normalize_percentile_triple_pure, regression_delta_bps_pure, validate_percentile_triple_pure,
};

#[test]
fn g148_perf_snapshot_json_roundtrip_and_digest_determinism() {
    let samples = [12.5, 14.2, 13.0, 19.8, 15.1, 13.7, 14.4, 22.0, 13.9, 14.8];
    let metric_a =
        compute_metric_from_samples("weather_wetness_step", &samples, 1_000).expect("metric ok");
    let metric_b =
        compute_metric_from_samples("weather_wetness_step", &samples, 1_000).expect("metric ok");

    let json_a = serde_json::to_string(&metric_a).expect("serialize metric");
    let json_b = serde_json::to_string(&metric_b).expect("serialize metric");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());

    let round_trip: serde_json::Value = serde_json::from_str(&json_a).expect("parse json");
    assert_eq!(round_trip["name"], "weather_wetness_step");
    assert!(metric_a.p50_ms <= metric_a.p95_ms);
    assert!(metric_a.p95_ms <= metric_a.p99_ms);
    assert!(metric_a.ops_per_sec.is_finite() && metric_a.ops_per_sec >= 0.0);

    let mut d1 = DigestBuilder::new();
    d1.write_quantized_f64(metric_a.p50_ms);
    d1.write_quantized_f64(metric_a.p95_ms);
    d1.write_quantized_f64(metric_a.p99_ms);

    let mut d2 = DigestBuilder::new();
    d2.write_quantized_f64(metric_b.p50_ms);
    d2.write_quantized_f64(metric_b.p95_ms);
    d2.write_quantized_f64(metric_b.p99_ms);
    assert_eq!(d1.finish(), d2.finish());
}

#[test]
fn g148_regression_ratchet_and_percentile_guards() {
    for &(a, b, c) in &[(10, 5, 1), (10, 20, 15), (0, 0, 0), (100, 100, 100)] {
        let norm = normalize_percentile_triple_pure(a, b, c);
        assert!(norm.is_monotonic());
        assert!(validate_percentile_triple_pure(norm.p50_us, norm.p95_us, norm.p99_us).is_ok());
    }

    assert_eq!(
        clamp_regression_threshold_bps_pure(u64::MAX),
        HARD_MAX_REGRESSION_BPS
    );
    assert_eq!(
        regression_delta_bps_pure(0, 50),
        Err(PerfBoundError::ZeroBaselineLatency)
    );
    assert_eq!(regression_delta_bps_pure(200, 150), Ok(0));
    assert_eq!(regression_delta_bps_pure(200, 220), Ok(1_000));
    assert_eq!(check_regression_gate_pure(200, 220, 1_000), Ok(1_000));
    assert!(check_regression_gate_pure(200, 221, 1_000).is_err());

    // Non-finite and negative sample rejections.
    assert!(compute_metric_from_samples("empty", &[], 1).is_err());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        assert!(compute_metric_from_samples("bad", &[1.0, bad], 1).is_err());
    }
}
