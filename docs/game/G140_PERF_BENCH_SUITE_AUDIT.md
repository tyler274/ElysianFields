# G140 Audit Report: `ef-perf-bench-suite`

## Scope

- Crate: `crates/ef-perf-bench-suite`
- Branch: `feat/g140-perf-bench-suite-audit` (off `afab5578`)
- Source files audited in full (2,755 lines):
  - `src/benchmarks.rs` (807 lines)
  - `src/complex_board_ux_stress_bench.rs` (401 lines)
  - `src/lib.rs` (55 lines) - `#![forbid(unsafe_code)]`
  - `src/main.rs` (214 lines) - `#![forbid(unsafe_code)]`
  - `src/metrics.rs` (284 lines)
  - `src/percentile_and_regression_bounds.rs` (214 lines) - `#![forbid(unsafe_code)]`, 2 zero-escape `#[kani::proof]` harnesses untouched
  - `src/ratchet.rs` (409 lines)
  - `src/ux_hotloop_benches.rs` (371 lines)

## Findings and Fixes

1. **Unbounded `iterations` / `warmup` allocation and loop DoS (`src/benchmarks.rs`, `src/complex_board_ux_stress_bench.rs`, `src/ux_hotloop_benches.rs`, `src/lib.rs`)**
   - `run_all_benchmarks`, `run_single_benchmark`, `run_complex_board_ux_stress_suite`, and `run_ux_hotloop_benchmarks` only checked `iterations == 0`, allowing `u32::MAX` to trigger `Vec::with_capacity(iterations as usize)` OOM panics or unbounded warmup loops.
   - Added and re-exported `MAX_BENCH_ITERATIONS = 100_000` and rejected `iterations == 0 || iterations > MAX_BENCH_ITERATIONS` and `warmup > MAX_BENCH_ITERATIONS` fail-closed with `BenchSuiteError::InvalidIterations`.

2. **Infinite `ops_per_sec` and `usize` percentile multiplication overflow (`src/metrics.rs`, `src/complex_board_ux_stress_bench.rs`)**
   - `compute_metric_from_samples` divided `1_000.0 / mean_ms` without checking finiteness of the quotient; subnormal positive samples such as `1.0e-320` produced `ops_per_sec = f64::INFINITY`, violating `BenchMetric::has_valid_stats()`. Now clamps non-finite quotients to `0.0`.
   - `nearest_rank` and `percentile_sorted` multiplied `len * percentile` in `usize`. Widened to `u128` with `saturating_mul` and guarded `den == 0` in `percentile_sorted`.
   - Replaced `t0.elapsed().as_micros() as u64` in `measure_us` with `u64::try_from(...).unwrap_or(u64::MAX)`.

3. **Unbounded JSON report parsing and CLI file reads (`src/ratchet.rs`, `src/main.rs`, `src/lib.rs`)**
   - Added and re-exported `MAX_REPORT_JSON_BYTES = 16 * 1024 * 1024`.
   - `compare_json_reports` rejects oversized baseline or candidate JSON payloads before invoking `serde_json::from_str`.
   - `ef-perf-cli check-ratchet` checks file metadata size via `read_bounded_report_file` before reading into memory.

## Non-Blocking Observations

- All 8 `src/*.rs` files were already 100% pure ASCII with zero gated tokens and zero production `unsafe` code.
- `src/percentile_and_regression_bounds.rs` already uses pure `u128` overflow-safe arithmetic and preserves both zero-escape Kani harnesses.
- `DigestBuilder::write_quantized_f64` saturates extreme finite floats (`> 1e12`) in Rust 2024; left intact to preserve deterministic benchmark digests.

## Regression Tests

- Added `crates/ef-perf-bench-suite/tests/g140_perf_bench_suite_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Oversized `iterations` / `warmup` rejected fail-closed across `run_all_benchmarks`, `run_single_benchmark`, `run_complex_board_ux_stress_suite`, and `run_ux_hotloop_benchmarks`.
  - Subnormal `1.0e-320` sample yielding finite `ops_per_sec == 0.0` and passing `has_valid_stats()`.
  - `compare_json_reports` rejecting oversized baseline and candidate payloads fail-closed.

## Verification

- `cargo fmt -p ef-perf-bench-suite -- --check`: PASS
- `cargo clippy -j 2 -p ef-perf-bench-suite --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-perf-bench-suite --lib --tests --offline --locked`: PASS (20/20: 0 lib, 1 main, 1 complex_board_ux_stress_bench_tests, 3 audit, 3 qa, 3 percentile_and_regression_bounds_tests, 7 perf_bench_suite_tests, 2 ux_hotloop_bench_tests)
- `python3 scripts/check_wall.py`: PASS (3442 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=9 src_checked=8 escapes=0`)
