# M1 Streaming Perf Bounds

Pure-integer bounds module in `m1-streaming-perf` (`streaming_budget_and_eviction_bounds.rs`) enforcing per-frame streaming byte budgets, prefetch queue caps, and overflow-safe cache eviction conservation.

## Reused Crate Constants

- `DEFAULT_PREFETCH_QUEUE_CAP` aliases `engine::RECENT_DELTA_RING_CAPACITY` (`256`).
- `MAX_PREFETCH_QUEUE_CAP` aliases `engine::DEFAULT_MAX_RETAINED_BLOCKS` (`1024`).

## Bounds and Helpers

- Per-frame streaming byte budget (`1024..=4_194_304`, default `262_144`): `clamp_frame_stream_bytes_pure`, `validate_frame_stream_bytes_pure`, `admit_frame_bytes_pure`.
- Prefetch queue capacity (`1..=1024`): `clamp_prefetch_queue_cap_pure`, `validate_prefetch_queue_cap_pure`.
- Cache eviction conservation (`retained_bytes + evicted_bytes == prior_bytes`, `retained_bytes <= max_cache_bytes`): `plan_cache_eviction_pure`, `validate_cache_eviction_pure`.

## Verification Harnesses

- `kani_frame_stream_budget_and_prefetch_queue_bounds`
- `kani_cache_eviction_conservation_exact`
