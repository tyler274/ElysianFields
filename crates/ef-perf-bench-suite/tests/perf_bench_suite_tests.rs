//! Integration tests for `ef-perf-bench-suite` and `ef-perf-cli`.

use std::fs;
use std::process::Command;

use ef_perf_bench_suite::{
    BENCH_NAMES, BenchConfig, BenchMetric, BudgetCap, HardwareClass, PerfReportV1, RatchetError,
    SCHEMA_VERSION, check_report_budgets, compare_against_baseline, compare_json_reports,
    compute_metric_from_samples, run_all_benchmarks,
};

fn synthetic_metric(
    name: &str,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
    digest: u64,
) -> BenchMetric {
    BenchMetric {
        name: name.to_owned(),
        iterations: 10,
        p50_ms: p50,
        p95_ms: p95,
        p99_ms: p99,
        max_ms: max,
        ops_per_sec: if p50 > 0.0 { 1_000.0 / p50 } else { 0.0 },
        deterministic_digest: digest,
    }
}

fn synthetic_report(class: HardwareClass, metrics: Vec<BenchMetric>) -> PerfReportV1 {
    PerfReportV1::new(class, "synthetic-test-device", metrics)
}

#[test]
fn all_six_benchmarks_are_deterministic_and_ordered() {
    let config = BenchConfig {
        warmup_iterations: 1,
        iterations: 3,
        hardware_class: HardwareClass::HeadlessCi,
        device_label: "headless-ci-test".to_owned(),
    };

    let run_a = run_all_benchmarks(&config).expect("first benchmark run should succeed");
    let run_b = run_all_benchmarks(&config).expect("second benchmark run should succeed");

    assert_eq!(run_a.schema_version, SCHEMA_VERSION);
    assert_eq!(run_a.hardware_class, HardwareClass::HeadlessCi);
    assert_eq!(run_a.metrics.len(), BENCH_NAMES.len());
    assert_eq!(run_b.metrics.len(), BENCH_NAMES.len());

    for expected_name in BENCH_NAMES {
        let ma = run_a
            .metric(expected_name)
            .unwrap_or_else(|| panic!("missing metric '{expected_name}' in run A"));
        let mb = run_b
            .metric(expected_name)
            .unwrap_or_else(|| panic!("missing metric '{expected_name}' in run B"));

        assert_eq!(ma.iterations, 3);
        assert!(
            ma.has_valid_stats(),
            "invalid stats for {expected_name}: {ma:?}"
        );
        assert!(
            mb.has_valid_stats(),
            "invalid stats for {expected_name}: {mb:?}"
        );
        assert_eq!(
            ma.deterministic_digest, mb.deterministic_digest,
            "digest mismatch across repeat runs for {expected_name}"
        );
        assert_ne!(
            ma.deterministic_digest, 0,
            "digest must be non-zero for {expected_name}"
        );
        println!(
            "PERF_SUITE[{}] p50={:.4}ms p95={:.4}ms p99={:.4}ms max={:.4}ms ops/s={:.1} digest={:#018x}",
            ma.name,
            ma.p50_ms,
            ma.p95_ms,
            ma.p99_ms,
            ma.max_ms,
            ma.ops_per_sec,
            ma.deterministic_digest
        );
    }
}

#[test]
fn budget_caps_fail_closed_on_breach_or_missing_metric() {
    let report = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 1.0, 2.0, 3.0, 4.0, 0xAA)],
    );
    check_report_budgets(
        &report,
        &[BudgetCap {
            name: "alpha".to_owned(),
            max_p99_ms: 5.0,
        }],
    )
    .expect("within budget cap");

    assert!(matches!(
        check_report_budgets(
            &report,
            &[BudgetCap {
                name: "alpha".to_owned(),
                max_p99_ms: 2.5,
            }],
        ),
        Err(RatchetError::BudgetExceeded { count: 1, .. })
    ));

    assert!(matches!(
        check_report_budgets(
            &report,
            &[BudgetCap {
                name: "missing".to_owned(),
                max_p99_ms: 5.0,
            }],
        ),
        Err(RatchetError::MissingMetric { .. })
    ));

    assert!(matches!(
        check_report_budgets(
            &report,
            &[BudgetCap {
                name: "alpha".to_owned(),
                max_p99_ms: f64::NAN,
            }],
        ),
        Err(RatchetError::InvalidThreshold { .. })
    ));
}

#[test]
fn ratchet_passes_on_equal_or_faster_candidate() {
    let base = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![
            synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0xAAAA),
            synthetic_metric("beta", 20.0, 22.0, 25.0, 26.0, 0xBBBB),
        ],
    );
    let faster = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![
            synthetic_metric("alpha", 9.0, 11.0, 13.0, 14.0, 0xAAAA),
            synthetic_metric("beta", 20.0, 22.0, 25.0, 26.0, 0xBBBB),
        ],
    );

    let same = compare_against_baseline(&base, &base, 5.0).expect("equal run must pass");
    assert!(same.passed);
    assert_eq!(same.metrics_checked, 2);

    let win = compare_against_baseline(&base, &faster, 0.0).expect("faster run must pass at 0%");
    assert!(win.passed);
    assert!(win.deltas[0].p50_delta_pct < 0.0);
}

#[test]
fn ratchet_fails_closed_on_percentile_regression() {
    let base = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 10.0, 12.0, 14.0, 16.0, 0x1234)],
    );
    let regressed_p50 = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 12.0, 12.5, 14.2, 16.2, 0x1234)],
    );
    let regressed_p99 = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 10.0, 12.0, 18.0, 19.0, 0x1234)],
    );

    let err_p50 = compare_against_baseline(&base, &regressed_p50, 10.0)
        .expect_err("p50 regression must fail closed");
    assert!(matches!(
        err_p50,
        RatchetError::RegressionExceeded { count: 1, .. }
    ));

    let err_p99 = compare_against_baseline(&base, &regressed_p99, 10.0)
        .expect_err("p99 regression must fail closed");
    assert!(matches!(
        err_p99,
        RatchetError::RegressionExceeded { count: 1, .. }
    ));
}

#[test]
fn ratchet_fails_closed_on_missing_metric_and_hardware_mismatch() {
    let base = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![
            synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0x11),
            synthetic_metric("beta", 5.0, 6.0, 7.0, 8.0, 0x22),
        ],
    );
    let missing = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0x11)],
    );
    let wrong_hw = synthetic_report(
        HardwareClass::DesktopRtGpu,
        vec![
            synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0x11),
            synthetic_metric("beta", 5.0, 6.0, 7.0, 8.0, 0x22),
        ],
    );

    assert!(matches!(
        compare_against_baseline(&base, &missing, 10.0),
        Err(RatchetError::MissingMetric { .. })
    ));
    assert!(matches!(
        compare_against_baseline(&base, &wrong_hw, 10.0),
        Err(RatchetError::HardwareClassMismatch {
            baseline: HardwareClass::HeadlessCi,
            candidate: HardwareClass::DesktopRtGpu,
        })
    ));
}

#[test]
fn ratchet_fails_closed_on_non_finite_digest_or_schema_errors() {
    let base = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0x11)],
    );

    let nan_cand = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", f64::NAN, 12.0, 14.0, 15.0, 0x11)],
    );
    assert!(matches!(
        compare_against_baseline(&base, &nan_cand, 10.0),
        Err(RatchetError::InvalidMetricValue { .. })
    ));

    let inf_cand = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric(
            "alpha",
            10.0,
            f64::INFINITY,
            14.0,
            15.0,
            0x11,
        )],
    );
    assert!(matches!(
        compare_against_baseline(&base, &inf_cand, 10.0),
        Err(RatchetError::InvalidMetricValue { .. })
    ));

    let bad_order = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 15.0, 12.0, 14.0, 16.0, 0x11)],
    );
    assert!(matches!(
        compare_against_baseline(&base, &bad_order, 10.0),
        Err(RatchetError::InvalidPercentileOrder { .. })
    ));

    let digest_diff = synthetic_report(
        HardwareClass::HeadlessCi,
        vec![synthetic_metric("alpha", 10.0, 12.0, 14.0, 15.0, 0x99)],
    );
    assert!(matches!(
        compare_against_baseline(&base, &digest_diff, 10.0),
        Err(RatchetError::DigestMismatch { .. })
    ));

    let mut bad_schema = base.clone();
    bad_schema.schema_version = "9.9".to_owned();
    assert!(matches!(
        compare_against_baseline(&base, &bad_schema, 10.0),
        Err(RatchetError::SchemaMismatch { .. })
    ));

    assert!(matches!(
        compare_json_reports("{bad", "{}", 10.0),
        Err(RatchetError::JsonParse { .. })
    ));

    assert!(compute_metric_from_samples("empty", &[], 1).is_err());
    assert!(compute_metric_from_samples("nan", &[f64::NAN], 1).is_err());
}

#[test]
fn hardware_class_fps_validity_and_cli_round_trip() {
    assert!(!HardwareClass::HeadlessCi.is_valid_for_gpu_fps());
    assert!(!HardwareClass::SoftwareWebGpu.is_valid_for_gpu_fps());
    assert!(HardwareClass::MobileSoc.is_valid_for_gpu_fps());
    assert!(HardwareClass::DesktopRtGpu.is_valid_for_gpu_fps());

    let bin = env!("CARGO_BIN_EXE_ef-perf-cli");
    let tmp_dir = std::env::temp_dir().join(format!("ef-perf-cli-test-{}", std::process::id()));
    fs::create_dir_all(&tmp_dir).expect("create temp dir");
    let baseline_path = tmp_dir.join("baseline.json");
    let regressed_path = tmp_dir.join("regressed.json");

    let write_out = Command::new(bin)
        .args([
            "write-baseline",
            baseline_path.to_str().expect("utf8 path"),
            "--warmup",
            "1",
            "--iterations",
            "2",
        ])
        .output()
        .expect("run write-baseline");
    assert!(
        write_out.status.success(),
        "write-baseline failed: {}",
        String::from_utf8_lossy(&write_out.stderr)
    );

    let pass_out = Command::new(bin)
        .args([
            "check-ratchet",
            baseline_path.to_str().expect("utf8 path"),
            baseline_path.to_str().expect("utf8 path"),
            "--max-pct",
            "5.0",
            "--json",
        ])
        .output()
        .expect("run check-ratchet pass");
    assert!(
        pass_out.status.success(),
        "check-ratchet pass failed: {}",
        String::from_utf8_lossy(&pass_out.stderr)
    );

    let mut regressed: PerfReportV1 =
        serde_json::from_str(&fs::read_to_string(&baseline_path).expect("read baseline"))
            .expect("parse baseline");
    regressed.metrics[0].p99_ms = regressed.metrics[0].p99_ms * 2.0 + 1.0;
    regressed.metrics[0].max_ms = regressed.metrics[0].max_ms.max(regressed.metrics[0].p99_ms);
    fs::write(
        &regressed_path,
        serde_json::to_string_pretty(&regressed).expect("serialize regressed"),
    )
    .expect("write regressed");

    let fail_out = Command::new(bin)
        .args([
            "check-ratchet",
            baseline_path.to_str().expect("utf8 path"),
            regressed_path.to_str().expect("utf8 path"),
            "--max-pct",
            "5.0",
        ])
        .output()
        .expect("run check-ratchet fail");
    assert!(
        !fail_out.status.success(),
        "regressed report must fail CLI ratchet"
    );

    let run_json = Command::new(bin)
        .args(["run", "--warmup", "1", "--iterations", "2", "--json"])
        .output()
        .expect("run --json");
    assert!(
        run_json.status.success(),
        "run --json failed: {}",
        String::from_utf8_lossy(&run_json.stderr)
    );
    let parsed: PerfReportV1 =
        serde_json::from_slice(&run_json.stdout).expect("parse run --json output");
    assert_eq!(parsed.metrics.len(), BENCH_NAMES.len());

    let _ = fs::remove_dir_all(&tmp_dir);
}
