# G140 Asset Streaming Priority Queue, Eviction, and Budget QA

Integration QA suite added at
`crates/ef-asset-streaming/tests/g140_asset_streaming_qa_tests.rs` exercising
`ef-asset-streaming` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Priority Queue Ordering & Frame Upload Budgets**:
   - Verifies platform upload budget caps (`DesktopHardwareRt` vs
     `BrowserWebGpuPbr`), deterministic priority ordering (`mip_urgency` ->
     `screen_coverage_px` -> `requested_frame` -> FIFO), rejection of oversized
     requests, deferred spillover into the next frame, and budget conservation.
2. **Fence-Pinned LRU Eviction & Residency/Mip Bounds**:
   - Confirms `FencePinnedLruPool` refuses to evict pinned slots
     (`PoolExhausted`), evicts only fence-cleared slots with bumped generation
     tags, and passes `verify_no_use_after_free()`.
   - Validates `StreamingResidencyBudgetGuard` clamping for budget bytes,
     in-flight I/O queue caps (`1..=256`), mip-target clamping, fail-closed
     `ResidencyOverflow` / `EvictionUnderflow` / `IoQueueFull`, and
     `is_budget_conserved()`.
3. **Deterministic Residency & Showcase Digests**:
   - Checks identical non-zero `StreamingResidencyBudgetGuard::digest_u64()`
     values and deterministic `run_asset_streaming_showcase()` report digests.
