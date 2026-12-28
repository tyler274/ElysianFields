# G140 Bevy ECS Verifier Schedule Ordering and Invariant QA

Integration QA suite added at
`crates/ef-ecs-verifier/tests/g140_ecs_verifier_qa_tests.rs` exercising
`ef-ecs-verifier` public APIs (this crate owns static schedule conflict and
`ApplyDeferred` barrier verification, deterministic wave partitioning,
archetype slot/generation accounting, and verifier report digests; wall-clock
tick-budget clamping lives in runtime crates).

## Verified Invariants

1. **Schedule Ordering, Barriers & Wave Remediation**:
   - Confirms both `build_ef_render_graph_schedule()` (6 systems) and
     `build_live_client_loop_schedule()` (10 systems) verify sound with zero
     remaining dirty markers.
   - Verifies an unsynced deferred `Create` -> read hazard triggers
     `ConflictKind::ResidualDirtyRead`, is remediated cleanly via
     `materialize_wave_plan`, and that dependency cycles and duplicate barriers
     fail closed.
2. **Archetype Capacity, Generation & Invariant Accounting Conservation**:
   - Exercises `clamp_archetype_capacity`, `ArchetypeSlotState::spawn_entity`
     cap enforcement, overflow-safe `next_entity_generation_checked` at
     `u32::MAX`, and exact `passed + failed + skipped == total > 0`
     conservation via `InvariantCheckAccounting`.
3. **Deterministic Showcase Digest & JSON Round-Trip**:
   - Verifies `run_ecs_verifier_showcase()` produces identical non-zero
     `report_digest` values and lossless JSON round-trips.
