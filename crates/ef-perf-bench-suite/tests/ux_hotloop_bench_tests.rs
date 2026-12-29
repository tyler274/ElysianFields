//! Integration tests for UX and core hot-loop CPU microbenchmarks and fail-closed budgets.

use ef_perf_bench_suite::{
    BudgetCap, HardwareClass, RatchetError, SCHEMA_VERSION, UX_HOTLOOP_BENCH_NAMES,
    UX_HOTLOOP_DEVICE_LABEL, UxHotloopConfig, UxHotloopError, default_ux_hotloop_budgets,
    run_ux_hotloop_benchmarks, run_ux_hotloop_with_budgets,
};

#[test]
fn ux_hotloop_benches_are_deterministic_and_labeled_dev_cpu() {
    let config = UxHotloopConfig {
        warmup_iterations: 1,
        iterations: 5,
        ..UxHotloopConfig::default()
    };

    let run_a = run_ux_hotloop_benchmarks(&config).expect("first ux hotloop run succeeds");
    let run_b = run_ux_hotloop_benchmarks(&config).expect("second ux hotloop run succeeds");

    assert_eq!(run_a.schema_version, SCHEMA_VERSION);
    assert_eq!(run_a.hardware_class, HardwareClass::HeadlessCi);
    assert!(!run_a.hardware_class.is_valid_for_gpu_fps());
    assert_eq!(run_a.device_label, UX_HOTLOOP_DEVICE_LABEL);
    assert!(run_a.device_label.contains("dev CPU"));
    assert_eq!(run_a.metrics.len(), UX_HOTLOOP_BENCH_NAMES.len());

    for name in UX_HOTLOOP_BENCH_NAMES {
        let ma = run_a.metric(name).expect("metric present in run A");
        let mb = run_b.metric(name).expect("metric present in run B");
        assert!(ma.has_valid_stats(), "invalid stats for {name}: {ma:?}");
        assert!(mb.has_valid_stats(), "invalid stats for {name}: {mb:?}");
        assert_eq!(ma.iterations, 5);
        assert_ne!(ma.deterministic_digest, 0);
        assert_eq!(ma.deterministic_digest, mb.deterministic_digest);
        println!(
            "UX_HOTLOOP[{}] p50={:.4}ms p95={:.4}ms p99={:.4}ms max={:.4}ms ops/s={:.1} digest={:#018x}",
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
fn ux_hotloop_default_budgets_pass_and_tight_caps_fail_closed() {
    let config = UxHotloopConfig {
        warmup_iterations: 1,
        iterations: 3,
        ..UxHotloopConfig::default()
    };

    let caps = default_ux_hotloop_budgets();
    assert_eq!(caps.len(), UX_HOTLOOP_BENCH_NAMES.len());
    run_ux_hotloop_with_budgets(&config, &caps).expect("default dev CPU budgets pass");

    // Deliberately impossible 0.0001 ms cap must fail closed.
    let impossible = vec![BudgetCap {
        name: UX_HOTLOOP_BENCH_NAMES[3].to_owned(),
        max_p99_ms: 0.0001,
    }];
    assert!(matches!(
        run_ux_hotloop_with_budgets(&config, &impossible),
        Err(UxHotloopError::Budget(RatchetError::BudgetExceeded {
            count: 1,
            ..
        }))
    ));

    // Missing metric cap must fail closed.
    let missing = vec![BudgetCap {
        name: "nonexistent_ux_hotloop".to_owned(),
        max_p99_ms: 100.0,
    }];
    assert!(matches!(
        run_ux_hotloop_with_budgets(&config, &missing),
        Err(UxHotloopError::Budget(RatchetError::MissingMetric { .. }))
    ));

    // Non-finite cap must fail closed.
    let nan_cap = vec![BudgetCap {
        name: UX_HOTLOOP_BENCH_NAMES[0].to_owned(),
        max_p99_ms: f64::NAN,
    }];
    assert!(matches!(
        run_ux_hotloop_with_budgets(&config, &nan_cap),
        Err(UxHotloopError::Budget(
            RatchetError::InvalidThreshold { .. }
        ))
    ));

    // Zero measured iterations must fail closed.
    let bad_cfg = UxHotloopConfig {
        iterations: 0,
        ..UxHotloopConfig::default()
    };
    assert!(run_ux_hotloop_benchmarks(&bad_cfg).is_err());
}
