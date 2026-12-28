# G140.212: `ef-gpu-ecs-swarms` QA Verification

## Scope
Integration QA suite in `crates/ef-gpu-ecs-swarms/tests/g140_gpu_ecs_swarms_qa_tests.rs` exercising the public API of `ef-gpu-ecs-swarms` with zero source edits and zero new dependencies.

## Verified Invariants
- **Entity Capacity Bounds and Slot Rollback**:
  - `GpuSubEcs::spawn` rejects archetype table overflow with `TableCapacityExceeded` and rolls back the allocated dense entity slot so `available_slots()` stays unchanged.
  - Exhausting `max_entities` returns `EntityPoolExhausted`, out-of-bounds handles fail with `InvalidEntity`, and reclaimed slots bump generation so stale handles are rejected.
- **Ping-Pong Compaction Conservation and Token Bucket Bounds**:
  - `ping_pong_swap`, `are_ping_pong_slots_disjoint`, and `validate_ping_pong_compaction_step` reject overlapping buffers, capacity violations, and conservation mismatches (`live_out + reclaimed != live_in`).
  - `fold_token_buckets`, `unfold_token_bucket`, and `batch_remove_from_bucket` enforce `MAX_TOKENS_PER_BUCKET` (`65_536`) and exact token conservation without partial mutation on error.
  - `plan_bucket_batch_dispatch` rejects batches over `MAX_COMPACTION_BUCKETS` (`256`), and `plan_massive_swarm_dispatch` skips zero-work dispatches while rejecting `workgroup_size == 0`.
  - Multi-frame `GpuSubEcs::compact_all` + `sync_barrier` conserve surviving and reclaimed entity counts exactly.
- **48-Byte `FrameStatGpu` Layout, Alignment, Ring Wrap, and Arena Conservation**:
  - `FrameStatGpu`, `SwarmFrameStatGpu`, `SwarmInstanceGpu`, and `GpuSwarmDispatchPlan` match their exact packed sizes (`48`, `48`, `48`, `64` bytes) with 16-byte alignment on GPU-facing structs.
  - `FrameStatRing` wraps cleanly in chronological order on `bulk_readback_at_capture()`, sets `FRAME_STAT_FLAG_CAPTURE_READY`, and `audit_swarm_arena_conservation` confirms zero leaked bytes.
- **Deterministic CPU Reference Parity and Showcase Digest**:
  - `execute_tokens_serial` produces identical `ParallelBatchDigest` regardless of input entity ordering.
  - `run_gpu_ecs_swarm_showcase()` produces identical reports and digests across runs with `bulk_readback_calls == 1` and `arena_audit.conservation_verified == true`.
