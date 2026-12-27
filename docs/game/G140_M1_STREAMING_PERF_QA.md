# G140.256 QA Report: `m1-streaming-perf`

Pure-ASCII QA verification for `crates/m1-streaming-perf` covering streaming byte-budget and eviction bounds, bounded ring buffers and retention clamping, and latency distribution statistics.

## Scope

- Added integration test suite: `crates/m1-streaming-perf/tests/g140_m1_streaming_perf_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens, zero local hash helpers).
- No production `src/`, `Cargo.toml`, `Cargo.lock`, or `assets/rules/` files were modified.

## Test Coverage

1. `streaming_budget_and_eviction_bounds_at_extremes`:
   - Exact min/max boundary clamping and validation for `MIN_FRAME_STREAM_BYTES..=MAX_FRAME_STREAM_BYTES` and `MIN_PREFETCH_QUEUE_CAP..=MAX_PREFETCH_QUEUE_CAP` (including `0`, `min - 1`, `max + 1`, and `u64::MAX`/`usize::MAX`).
   - `admit_frame_bytes_pure` under saturated queues and `u64::MAX` incoming byte counts, asserting exact conservation (`admitted + deferred == incoming`).
   - `plan_cache_eviction_pure` and `validate_cache_eviction_pure` at `(0, 0)`, exact fit, full eviction from `u64::MAX` to `0`, and conservation violation rejection.
2. `ring_buffers_retention_and_out_of_order_rejection`:
   - Fail-closed `NoActiveStreamingTurn` before `begin_assistant_stream`.
   - `set_max_retained_blocks(1)` clamping up to 64 and evicting oldest blocks.
   - Streaming `RECENT_DELTA_RING_CAPACITY + 40` chunks to verify exact FIFO ring capacity, oldest/newest sequence tracking, retained block cap, and `full_reparse_count() == 0`.
   - Out-of-order `OutOfOrderStreamChunk` rejection without mutating the ring.
   - `VirtualizedWindow` rejecting non-finite/zero viewport geometry, ignoring non-finite scroll deltas, clamping negative infinity scroll offset to `0.0`, and bounding `visible_range`.
3. `latency_distribution_stats_and_edge_cases`:
   - `LatencyDistributionUs::from_samples` for empty input, single sample, unsorted 11-sample input verifying `p50_us`, `p95_us`, `p99_us`, `max_us`, `mean_us`, and strict `> 50_000.0` stall counting.
   - Non-finite sample filtering (`NaN`, `+Inf`, `-Inf`) and zeroed fallback when no finite samples remain.

## Notes

- `LatencyDistributionUs::from_samples` retains only finite samples (`v.is_finite()`) before sorting and aggregating, preventing `NaN`/`+-Inf` from poisoning `mean_us`/`max_us`, and returns the zeroed empty distribution when none remain.
- `m1-streaming-perf` contains no standalone hash digest function.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p m1-streaming-perf -- --check`: PASS
- `cargo clippy -j 2 -p m1-streaming-perf --all-targets --offline --locked -- -D warnings`: PASS (2.32s)
- `cargo check -j 2 --target wasm32-unknown-unknown -p m1-streaming-perf --offline --locked`: PASS (1.91s)
- `cargo test -j 2 -p m1-streaming-perf --offline --locked`: PASS (10/10: 0 lib, 0 bin, 5 `feasibility`, 3 `g140_m1_streaming_perf_qa_tests`, 2 `streaming_budget_and_eviction_bounds_tests`, 0 doc-tests)
- `python3 scripts/check_wall.py`: PASS (3207 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room pure-ASCII and gated-token scan on owned files: PASS
