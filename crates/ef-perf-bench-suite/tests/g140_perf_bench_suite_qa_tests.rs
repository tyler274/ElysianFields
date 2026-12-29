//! Integration QA for `ef-perf-bench-suite`: percentile monotonicity and
//! overflow-safe regression delta math, frame-budget caps, fail-closed JSON
//! ratchet comparisons, and `compute_metric_from_samples` invariants.

#![forbid(unsafe_code)]

use ef_perf_bench_suite::{
    BENCH_FRAME_BUDGET_60FPS_US, BENCH_FRAME_BUDGET_120FPS_US, BenchMetric, BudgetCap,
    DEFAULT_MAX_REGRESSION_BPS, DEFAULT_MAX_REGRESSION_PCT, FRAME_BUDGET_60FPS_US,
    FRAME_BUDGET_120FPS_US, HARD_MAX_REGRESSION_BPS, HardwareClass, MetricsError, PerfBoundError,
    PerfReportV1, REGRESSION_BPS_SCALE, RatchetError, SCHEMA_VERSION, check_regression_gate_pure,
    check_report_budgets, clamp_regression_threshold_bps_pure, compare_against_baseline,
    compare_json_reports, compute_metric_from_samples, normalize_percentile_triple_pure,
    regression_delta_bps_pure, validate_percentile_triple_pure,
};

fn make_metric(name: &str, p50: f64, p95: f64, p99: f64, max: f64, digest: u64) -> BenchMetric {
    BenchMetric {
        name: name.to_owned(),
        iterations: 16,
        p50_ms: p50,
        p95_ms: p95,
        p99_ms: p99,
        max_ms: max,
        ops_per_sec: if p50 > 0.0 { 1_000.0 / p50 } else { 0.0 },
        deterministic_digest: digest,
    }
}

#[test]
fn percentile_monotonicity_normalization_and_regression_bps_hold() {
    assert_eq!(BENCH_FRAME_BUDGET_60FPS_US, FRAME_BUDGET_60FPS_US);
    assert_eq!(BENCH_FRAME_BUDGET_120FPS_US, FRAME_BUDGET_120FPS_US);
    const {
        assert!(BENCH_FRAME_BUDGET_120FPS_US < BENCH_FRAME_BUDGET_60FPS_US);
    }
    assert_eq!(REGRESSION_BPS_SCALE, 10_000);

    // Valid monotonic triple passes; inversions fail closed.
    let valid = validate_percentile_triple_pure(250, 500, 900).expect("monotonic triple");
    assert!(valid.is_monotonic());
    assert_eq!(
        validate_percentile_triple_pure(600, 500, 900),
        Err(PerfBoundError::NonMonotonicPercentiles {
            p50_us: 600,
            p95_us: 500,
            p99_us: 900,
        })
    );
    assert_eq!(
        validate_percentile_triple_pure(250, 950, 900),
        Err(PerfBoundError::NonMonotonicPercentiles {
            p50_us: 250,
            p95_us: 950,
            p99_us: 900,
        })
    );

    // Normalization repairs inverted triples into non-decreasing order.
    let fixed = normalize_percentile_triple_pure(800, 300, 100);
    assert!(fixed.is_monotonic());
    assert_eq!(fixed.p50_us, 800);
    assert_eq!(fixed.p95_us, 800);
    assert_eq!(fixed.p99_us, 800);

    // Overflow-safe regression BPS math and threshold gate enforcement.
    assert_eq!(
        regression_delta_bps_pure(0, 10),
        Err(PerfBoundError::ZeroBaselineLatency)
    );
    assert_eq!(regression_delta_bps_pure(2_000, 1_500), Ok(0));
    assert_eq!(regression_delta_bps_pure(2_000, 2_200), Ok(1_000));
    assert_eq!(
        regression_delta_bps_pure(1, u64::MAX),
        Ok(u128::from(u64::MAX - 1) * REGRESSION_BPS_SCALE)
    );
    assert_eq!(
        clamp_regression_threshold_bps_pure(u64::MAX),
        HARD_MAX_REGRESSION_BPS
    );
    assert_eq!(
        check_regression_gate_pure(1_000, 1_000, DEFAULT_MAX_REGRESSION_BPS),
        Ok(0)
    );
    assert_eq!(
        check_regression_gate_pure(1_000, 1_100, DEFAULT_MAX_REGRESSION_BPS),
        Ok(1_000)
    );
    assert_eq!(
        check_regression_gate_pure(1_000, 1_101, DEFAULT_MAX_REGRESSION_BPS),
        Err(PerfBoundError::RegressionThresholdExceeded {
            regression_bps: 1_010,
            max_regression_bps: DEFAULT_MAX_REGRESSION_BPS,
        })
    );
}

#[test]
fn compute_metric_from_samples_enforces_ordering_and_rejects_empty_or_nan() {
    let metric = compute_metric_from_samples("g140_sample", &[4.0, 1.0, 3.0, 2.0, 5.0], 0x1234)
        .expect("valid sample slice");
    assert_eq!(metric.name, "g140_sample");
    assert_eq!(metric.iterations, 5);
    assert!(metric.has_valid_stats());
    assert!(metric.p50_ms <= metric.p95_ms);
    assert!(metric.p95_ms <= metric.p99_ms);
    assert!(metric.p99_ms <= metric.max_ms);
    assert_eq!(metric.deterministic_digest, 0x1234);

    assert!(matches!(
        compute_metric_from_samples("empty", &[], 1),
        Err(MetricsError::EmptySamples { .. })
    ));
    assert!(matches!(
        compute_metric_from_samples("bad", &[1.0, f64::NAN], 1),
        Err(MetricsError::InvalidSample { .. })
    ));
}

#[test]
fn budget_caps_and_json_ratchet_fail_closed_on_regression_or_digest_drift() {
    let baseline = PerfReportV1::new(
        HardwareClass::HeadlessCi,
        "qa-baseline-host",
        vec![
            make_metric("draw_odds_query", 1.0, 1.5, 2.0, 2.5, 0xAAAA),
            make_metric("decklist_import_mtggoldfish", 2.0, 3.0, 4.0, 5.0, 0xBBBB),
        ],
    );
    assert_eq!(baseline.schema_version, SCHEMA_VERSION);

    // Budget caps accept healthy metrics and fail closed on breach or missing metric.
    check_report_budgets(
        &baseline,
        &[
            BudgetCap {
                name: "draw_odds_query".to_owned(),
                max_p99_ms: 2.0,
            },
            BudgetCap {
                name: "decklist_import_mtggoldfish".to_owned(),
                max_p99_ms: 5.0,
            },
        ],
    )
    .expect("within caps");

    assert!(matches!(
        check_report_budgets(
            &baseline,
            &[BudgetCap {
                name: "draw_odds_query".to_owned(),
                max_p99_ms: 1.9,
            }],
        ),
        Err(RatchetError::BudgetExceeded { .. })
    ));
    assert!(matches!(
        check_report_budgets(
            &baseline,
            &[BudgetCap {
                name: "missing_bench".to_owned(),
                max_p99_ms: 10.0,
            }],
        ),
        Err(RatchetError::MissingMetric { .. })
    ));

    // Identical baseline vs candidate passes JSON ratchet comparison cleanly.
    let within = PerfReportV1::new(
        HardwareClass::HeadlessCi,
        "qa-candidate-host",
        vec![
            make_metric("draw_odds_query", 1.05, 1.55, 2.05, 2.6, 0xAAAA),
            make_metric("decklist_import_mtggoldfish", 2.0, 3.0, 4.0, 5.0, 0xBBBB),
        ],
    );
    let base_json = serde_json::to_string(&baseline).expect("serialize baseline");
    let within_json = serde_json::to_string(&within).expect("serialize candidate");
    let ok = compare_json_reports(&base_json, &within_json, DEFAULT_MAX_REGRESSION_PCT)
        .expect("within tolerance passes");
    assert!(ok.passed);
    assert_eq!(ok.metrics_checked, 2);
    assert!(ok.deltas.iter().all(|d| d.digest_matched));

    // Regressed p99 fails closed with Err(RatchetError::Regressed).
    let regressed = PerfReportV1::new(
        HardwareClass::HeadlessCi,
        "qa-regressed-host",
        vec![
            make_metric("draw_odds_query", 2.0, 3.0, 4.0, 5.0, 0xAAAA),
            make_metric("decklist_import_mtggoldfish", 2.0, 3.0, 4.0, 5.0, 0xBBBB),
        ],
    );
    assert!(compare_against_baseline(&baseline, &regressed, DEFAULT_MAX_REGRESSION_PCT).is_err());

    // Digest drift fails closed even when latency improves.
    let drifted = PerfReportV1::new(
        HardwareClass::HeadlessCi,
        "qa-drifted-host",
        vec![
            make_metric("draw_odds_query", 0.5, 0.8, 1.0, 1.2, 0xDEAD),
            make_metric("decklist_import_mtggoldfish", 2.0, 3.0, 4.0, 5.0, 0xBBBB),
        ],
    );
    assert!(compare_against_baseline(&baseline, &drifted, DEFAULT_MAX_REGRESSION_PCT).is_err());
}
