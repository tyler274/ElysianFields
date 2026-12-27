# G140 Streaming Perf Non-Finite Sample Fix

Scope: `crates/m1-streaming-perf` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Root Cause

`LatencyDistributionUs::from_samples` previously sorted raw `f64` samples with `f64::total_cmp` without filtering out non-finite values, allowing `NaN`, `+Inf`, or `-Inf` samples to poison `max_us` and `mean_us`.

## Fix

- Added `samples_us.retain(|v| v.is_finite());` at the start of `LatencyDistributionUs::from_samples` in `crates/m1-streaming-perf/src/benchmark.rs` so non-finite values are excluded before emptiness checks, sorting, and aggregation (returning the safe zeroed empty distribution when no finite samples remain).
- Updated `crates/m1-streaming-perf/tests/g140_m1_streaming_perf_qa_tests.rs` to assert clean filtering of mixed `[100.0, NaN, +Inf, 200.0, -Inf]` and zeroed fallback for all-non-finite input.
