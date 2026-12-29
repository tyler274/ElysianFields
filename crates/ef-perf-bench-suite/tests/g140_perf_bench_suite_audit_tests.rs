#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-perf-bench-suite`.

use ef_perf_bench_suite::{
    BenchConfig, BenchSuiteError, HardwareClass, MAX_BENCH_ITERATIONS, MAX_REPORT_JSON_BYTES,
    RatchetError, UxHotloopConfig, compare_json_reports, compute_metric_from_samples,
    run_all_benchmarks, run_complex_board_ux_stress_suite, run_single_benchmark,
    run_ux_hotloop_benchmarks,
};

#[test]
fn oversized_iterations_and_warmup_fail_closed_without_oom() {
    let huge_iters = BenchConfig {
        warmup_iterations: 0,
        iterations: u32::MAX,
        hardware_class: HardwareClass::HeadlessCi,
        device_label: "audit-test".to_owned(),
    };
    assert!(matches!(
        run_all_benchmarks(&huge_iters),
        Err(BenchSuiteError::InvalidIterations {
            iterations: u32::MAX
        })
    ));
    assert!(matches!(
        run_single_benchmark("draw_odds_query", &huge_iters),
        Err(BenchSuiteError::InvalidIterations {
            iterations: u32::MAX
        })
    ));

    let huge_warmup = BenchConfig {
        warmup_iterations: MAX_BENCH_ITERATIONS + 1,
        iterations: 1,
        hardware_class: HardwareClass::HeadlessCi,
        device_label: "audit-test".to_owned(),
    };
    assert!(matches!(
        run_all_benchmarks(&huge_warmup),
        Err(BenchSuiteError::InvalidIterations { .. })
    ));

    assert!(matches!(
        run_complex_board_ux_stress_suite("audit-test", 0, u32::MAX),
        Err(BenchSuiteError::InvalidIterations {
            iterations: u32::MAX
        })
    ));
    assert!(matches!(
        run_complex_board_ux_stress_suite("audit-test", MAX_BENCH_ITERATIONS + 1, 1),
        Err(BenchSuiteError::InvalidIterations { .. })
    ));

    let huge_ux = UxHotloopConfig {
        warmup_iterations: 0,
        iterations: u32::MAX,
        ..UxHotloopConfig::default()
    };
    assert!(matches!(
        run_ux_hotloop_benchmarks(&huge_ux),
        Err(BenchSuiteError::InvalidIterations {
            iterations: u32::MAX
        })
    ));
}

#[test]
fn subnormal_sample_does_not_produce_infinite_ops_per_sec() {
    let metric = compute_metric_from_samples("tiny", &[1.0e-320_f64], 0x42)
        .expect("finite non-negative subnormal sample is accepted");
    assert!(metric.ops_per_sec.is_finite());
    assert_eq!(metric.ops_per_sec, 0.0);
    assert!(metric.has_valid_stats());
}

#[test]
fn compare_json_reports_rejects_oversized_payload_fail_closed() {
    let oversized = " ".repeat(MAX_REPORT_JSON_BYTES + 1);
    assert!(matches!(
        compare_json_reports(&oversized, "{}", 10.0),
        Err(RatchetError::JsonParse {
            side: "baseline",
            ..
        })
    ));
    assert!(matches!(
        compare_json_reports("{}", &oversized, 10.0),
        Err(RatchetError::JsonParse {
            side: "candidate",
            ..
        })
    ));
}
