# G140 Audit: `ef-gpu-ecs-swarms`

Scope: `crates/ef-gpu-ecs-swarms/src/` (GPU ECS swarm compute bounds, entity/buffer caps, non-finite float guards, dispatch overflow checks, pure-ASCII diagnostics).

## Findings and Fixes

- `crates/ef-gpu-ecs-swarms/src/soa_tables.rs`:
  1. `SoaTable::step_all`: rejected non-finite `gravity_y` (`NaN`/`Inf`) with `SwarmError::InvalidTimeStep`.
  2. `SoaTable::step_all`: guarded overflowing `dist_sq` (`px * px + py * py + pz * pz`) via max-component normalization (or origin reset for non-finite coordinates) so `f32::MAX` positions clamp cleanly to `bounds_radius` instead of producing `NaN` (`f32::MAX * 0.0`).
  3. `DenseEntityIndex::verify_invariants`: widened `alive_slot_count() + available_slots()` comparison to `u64` to prevent `u32` addition overflow.
- `crates/ef-gpu-ecs-swarms/src/token_buckets.rs`:
  1. `BatchedTriggerQueue::peel_one`: dropped zero-count entries in a loop instead of executing `last.trigger_count -= 1`, preventing underflow panic on malformed/deserialized batches.
  2. Replaced non-ASCII characters (`U+2014`, `U+00D7`) across 3 doc-comment lines with pure ASCII so all 10 `src/*.rs` files are 100% pure ASCII.
- Verification notes:
  - `#![forbid(unsafe_code)]` verified; existing zero-escape `#[cfg(kani)]` harnesses in `massive_token_swarm_compaction.rs` and `parallel_ecs_scheduler.rs` remain untouched.
- Regression tests added in `crates/ef-gpu-ecs-swarms/tests/g140_gpu_ecs_swarms_audit_tests.rs` (4 tests).
