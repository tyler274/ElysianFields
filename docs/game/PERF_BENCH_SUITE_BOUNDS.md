# Perf Bench Suite Percentile and Regression Bounds

This document summarizes the deterministic bounds enforced by
`ef_perf_bench_suite::percentile_and_regression_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Reuses `FRAME_BUDGET_60FPS_US` and `FRAME_BUDGET_120FPS_US`.

2. **Monotonic Percentile Triple Validation**
   - `validate_percentile_triple_pure` enforces `p50_us <= p95_us <= p99_us`
     and fails closed on inversions.
   - `normalize_percentile_triple_pure` repairs triples monotonically.

3. **Overflow-Safe Regression Basis-Point Delta**
   - `regression_delta_bps_pure` computes
     `ceil((candidate_us - baseline_us) * 10_000 / baseline_us)` using `u128`
     intermediate arithmetic (returning `0` on improvements and failing closed
     when `baseline_us == 0`).

4. **Fail-Closed Threshold Gate**
   - `clamp_regression_threshold_bps_pure` clamps thresholds into
     `0..=10_000` bps (default `1_000` bps = 10%).
   - `check_regression_gate_pure` rejects regressions exceeding the clamped
     threshold.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_percentile_triple_ordering_exact`
     - `kani_regression_bps_overflow_safe_and_fail_closed`
