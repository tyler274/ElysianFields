//! Integration tests for complex board-state CPU stress profiler and UX budget QA.

use ef_perf_bench_suite::{
    COMPLEX_BOARD_STRESS_NAMES, DEFAULT_STRESS_ITERATIONS, DEFAULT_STRESS_WARMUP,
    FRAME_BUDGET_60FPS_US, FRAME_BUDGET_120FPS_US, run_complex_board_ux_stress_suite,
};

#[test]
fn complex_board_ux_stress_suite_prints_real_cpu_metrics_and_checks_determinism() {
    let report = run_complex_board_ux_stress_suite(
        "AMD Ryzen 9 9950X3D 16-Core Processor (32 threads, Linux, headless CPU)",
        DEFAULT_STRESS_WARMUP,
        DEFAULT_STRESS_ITERATIONS,
    )
    .expect("run complex board stress suite");

    assert_eq!(report.results.len(), COMPLEX_BOARD_STRESS_NAMES.len());
    assert!(report.all_digests_deterministic, "non-deterministic digest");

    println!(
        "HOST='{}' profile='{}' 60fps_frame={}us 120fps_frame={}us",
        report.host_label, report.profile_mode, FRAME_BUDGET_60FPS_US, FRAME_BUDGET_120FPS_US
    );
    for r in &report.results {
        assert_ne!(r.digest, 0);
        assert!(r.min_us <= r.median_us);
        assert!(r.median_us <= r.p95_us);
        println!(
            "BENCH={} iters={} min={}us med={}us p95={}us cap60={}us({}) cap120={}us({}) digest={:#018x}",
            r.name,
            r.iterations,
            r.min_us,
            r.median_us,
            r.p95_us,
            r.budget.max_60fps_sub_us,
            r.within_60fps_budget,
            r.budget.max_120fps_sub_us,
            r.within_120fps_budget,
            r.digest
        );
    }

    // Re-run once to confirm digest parity across calls.
    let second = run_complex_board_ux_stress_suite("recheck", 1, 3).expect("second run");
    for (a, b) in report.results.iter().zip(second.results.iter()) {
        assert_eq!(a.digest, b.digest, "digest drift on {}", a.name);
    }
}
