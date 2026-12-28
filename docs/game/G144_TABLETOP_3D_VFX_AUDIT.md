# G144 Tabletop 3D & VFX Deep Audit

## Scope

Target crates audited under branch `feat/g144-tabletop-3d-vfx-audit` (base `e7369c71`):

1. `crates/ef-bevy-table-3d`
2. `crates/ef-tabletop-3d`
3. `crates/ef-bevy-ecs-tabletop`
4. `crates/ef-vfx-timeline`

All source and test files preserve `#![forbid(unsafe_code)]`, pure ASCII, zero `Cargo.toml`/`Cargo.lock` edits, and zero external network access.

## Findings & Fixes

### `crates/ef-tabletop-3d`
- **`src/layout.rs` (`sample_targeting_arc`)**: Sanitized `apex_height`, but previously allowed non-finite `start` or `end` vectors to poison every sampled Bezier point. Added finite-or-zero guards on both `start` and `end`.
- **`src/components.rs`, `src/constants.rs`, `src/playmat_and_zoom_bounds.rs`, `src/plugin.rs`**: Confirmed clean (unit quaternion guards, clamped `dt`, and Kani-proved integer playmat/slot/zoom bounds).

### `crates/ef-bevy-ecs-tabletop`
- **`src/arc.rs` (`sync_targeting_arcs`)**: Sanitized `arc.start`, `arc.end`, `arc.apex_height`, and capped `arc.sample_count` to `MAX_ARC_SAMPLES` even when endpoint `Transform` lookups miss, keeping the ECS component itself clean.
- **`src/plugin.rs` (`step_card_physics_and_transforms`)**: Wrote back normalized `current_rot` when `alpha == 0.0` (zero or non-finite `dt`) so a non-finite entity rotation is repaired immediately instead of lingering.
- **`src/a11y.rs`, `src/components.rs`, `src/events.rs`, `src/tabletop_pool_and_batch_sync_bounds.rs`**: Confirmed clean (non-finite spring guards, bounded interaction logs, exact pool/batch-sync conservation).

### `crates/ef-bevy-table-3d`
- **`src/scene_3d.rs` (`Table3dBurstRingQueue::spawn_burst`)**: Sanitized incoming burst `center` via `sanitize_world_coord` before offsetting `center[1] + 0.06` so non-finite spawn positions cannot poison active burst rings.
- **`src/fx_math.rs`, `src/gemcut_bridge.rs`, `src/resources.rs`, `src/rig_binding.rs`, `src/swarm_bridge.rs`, `src/systems.rs`, `src/table_slot_and_orbit_bounds.rs`, `src/weather_gem_bridge.rs`**: Confirmed clean (strictly bounded weather/gem reduced-motion flash caps, LDR hue-preserving emissive clamping, wrapped phases, and finite transform/camera sanitization).

### `crates/ef-vfx-timeline`
- **`src/timeline.rs`, `src/vfx_keyframe_and_duration_bounds.rs`**: Confirmed clean (chronological sorting, `0 ms` skip-mode blocking guarantees, non-finite and out-of-range parameter rejection, saturating `step_ms`, and deterministic FNV-1a digests).

## New QA Suites

- `crates/ef-tabletop-3d/tests/g144_tabletop_3d_audit_qa.rs`
- `crates/ef-bevy-ecs-tabletop/tests/g144_ecs_tabletop_audit_qa.rs`
- `crates/ef-bevy-table-3d/tests/g144_bevy_table_3d_audit_qa.rs`
- `crates/ef-vfx-timeline/tests/g144_vfx_timeline_audit_qa.rs`
