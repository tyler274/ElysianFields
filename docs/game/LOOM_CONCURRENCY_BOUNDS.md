# Loom Concurrency Epoch Slot and Backpressure Bounds

This document summarizes the deterministic bounds enforced by
`ef_loom_concurrency::epoch_slot_and_backpressure_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features.

2. **Backpressure Watermark Clamping**
   - `clamp_backpressure_watermarks_pure` clamps queue capacity into
     `[1, 4_096]` and enforces `low_watermark <= high_watermark <= capacity`.
   - `classify_backpressure_pure` maps depth monotonically across
     `Normal -> Pressured -> Saturated`.

3. **Epoch-Slot Ring Wraparound**
   - Reuses `FENCE_LRU_SLOT_COUNT` as `DEFAULT_EPOCH_SLOT_COUNT`.
   - `epoch_slot_index_pure` and `next_epoch_slot_index_pure` guarantee ring
     indices strictly inside `0..clamp(slot_count)` without overflow.

4. **Exact Enqueue/Dequeue/Dropped Conservation**
   - `step_enqueue_pure` and `step_dequeue_one_pure` enforce
     `depth <= capacity` and `enqueued == dequeued + dropped + u64::from(depth)`.
   - Fails closed on `u64` counter overflow or empty-queue dequeue.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_backpressure_watermarks_and_epoch_slot_bounds`
     - `kani_queue_flow_exact_conservation`
