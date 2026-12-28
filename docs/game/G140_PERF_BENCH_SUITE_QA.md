# `ef-perf-bench-suite` Budget, Percentile, and Ratchet QA

Integration QA summary for `crates/ef-perf-bench-suite/tests/g140_perf_bench_suite_qa_tests.rs`.

## Verified Contracts

- **Frame budgets and percentile invariants**: confirms 60/120 FPS budget constant agreement (`BENCH_FRAME_BUDGET_120FPS_US < BENCH_FRAME_BUDGET_60FPS_US`), monotonic `validate_percentile_triple_pure` enforcement (`NonMonotonicPercentiles` on inversions), non-decreasing `normalize_percentile_triple_pure` repair, and overflow-safe `regression_delta_bps_pure` / `check_regression_gate_pure` math across zero baselines and `u64::MAX`.
- **Sample aggregation hygiene**: verifies `compute_metric_from_samples` produces finite, ordered `p50 <= p95 <= p99 <= max` statistics with exact digest retention, and rejects empty slices (`EmptySamples`) and `NaN` samples (`InvalidSample`).
- **Budget caps and fail-closed JSON ratchet**: checks `check_report_budgets` accepts in-budget reports and fails closed on `BudgetExceeded` and `MissingMetric`, and confirms `compare_json_reports` / `compare_against_baseline` pass within `DEFAULT_MAX_REGRESSION_PCT` while rejecting latency regressions and deterministic digest mismatches even when latency improves.
