# Bevy ECS Tabletop Bounds

Pure-integer entity-pool capacity clamping (`active <= max_entities`),
dirty-entity batch-sync cap clamping (`<= MAX_SYNC_BATCH`), and exact
`synced + deferred == dirty_total` conservation for `ef-bevy-ecs-tabletop`.

## Invariants

- **Entity-pool capacity**: `clamp_entity_pool_cap_pure` clamps caps into
  `[MIN_TABLETOP_ENTITY_CAP (1), MAX_TABLETOP_ENTITY_CAP (16_384)]` (default
  `2_048`); `TabletopEntityPoolState` fails closed on full spawn
  (`EntityPoolExhausted`) and empty despawn (`EntityPoolUnderflow`).
- **Batch-sync cap & conservation**: `clamp_sync_batch_pure` clamps batch caps
  into `[MIN_SYNC_BATCH (1), MAX_SYNC_BATCH (512)]` (default `128`);
  `plan_batch_sync_pure` enforces `synced <= eff_cap` and
  `synced + deferred == dirty_total`; `validate_sync_accounting_pure` rejects
  mismatched counts fail-closed.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`ECS_TABLETOP_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_entity_pool_capacity_and_spawn_despawn_bounds`
- `kani_batch_sync_cap_and_exact_conservation`
