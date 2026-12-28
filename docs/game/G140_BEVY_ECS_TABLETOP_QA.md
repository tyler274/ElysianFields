# G140 Bevy ECS Tabletop Pool and Batch-Sync QA

Integration test suite in
`crates/ef-bevy-ecs-tabletop/tests/g140_bevy_ecs_tabletop_qa_tests.rs`
verifying bounded entity-pool management, multi-tick batch-sync conservation,
and deterministic headless Bevy `0.20.1` snapshot ingestion.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `entity_pool_clamping_saturation_and_underflow_guards` | `TabletopEntityPoolState`, `clamp_entity_pool_cap_pure` | Monotonic clamping into `[1, 16_384]`; fill-to-cap exhaustion, drain-to-zero underflow, multi-cycle conservation |
| `batch_sync_multi_tick_drain_and_accounting_conservation` | `plan_batch_sync_pure`, `validate_sync_accounting_pure` | Multi-tick drain of `1_000` dirty entities under `DEFAULT_SYNC_BATCH`; `synced + deferred == dirty_total` and `synced <= MAX_SYNC_BATCH` including `u32::MAX`; mismatch detection |
| `headless_ecs_snapshot_ingest_update_despawn_and_digest_determinism` | `build_headless_ecs_tabletop_app`, `ingest_redacted_snapshot`, `ecs_snapshot_digest` | 4-seat snapshot yields exact `CardEntityIndex` count and identical digest across independent apps; updates reuse entities in place and removed cards despawn cleanly |
| `headless_ecs_states_arc_endpoints_and_physics_dt_safety` | `TabletopScreenState`, `TurnStepState`, `sample_cubic_bezier_arc`, `TabletopTimeStep` | Clean default states; finite Bezier arc matching endpoints; physics stepping safe under `0.0`, `NaN`, negative, and spike `dt` |
