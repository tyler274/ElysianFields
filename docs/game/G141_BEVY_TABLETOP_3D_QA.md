# G141 Bevy 0.20.1 ECS Tabletop and 3D Staging QA

Verified headless offline QA for `ef-bevy-ecs-tabletop` and `ef-bevy-table-3d`
(`#![forbid(unsafe_code)]`, zero `Cargo.toml` / `Cargo.lock` edits, zero runtime
changes).

## Scope

- `crates/ef-bevy-ecs-tabletop/tests/g141_bevy_ecs_tabletop_qa.rs` (4 tests)
- `crates/ef-bevy-table-3d/tests/g141_bevy_table_3d_qa.rs` (4 tests)

## Verified Invariants

### `ef-bevy-ecs-tabletop` (44/44 passing)

- **Zone, turn-step, and screen-state parity**: All 7 non-Ante `CardZone`
  variants round-trip with `ef_mtg_rules::ZoneKind` with pure-ASCII labels. All
  12 `TurnStepState::ALL_IN_ORDER` steps match CR 500-514 ordering, wrap once
  from `Cleanup` to `Untap`, and match `Phase::grants_normal_priority()`
  (`Untap` and `Cleanup` return `false`). Only `Mulligan`, `InMatch`, and
  `ColorChallenge` report `is_active_tabletop() == true`.
- **Physics and arc sanitization**: `TabletopCardSlot::new`,
  `TabletopCardPhysics::new`, `TabletopCardPhysics::step`, and
  `TargetingArcEntity::new` sanitize `NaN` / `INFINITY` / negative parameters to
  finite defaults. Slam impulses stay above `rest_height - 0.01` and settle back
  to `rest_height`. `sample_cubic_bezier_arc` returns `[]` for `0`, `[start]`
  for `1`, and caps polylines at `MAX_ARC_SAMPLES` (`256`).
- **Observer deduplication, ring-buffer cap, and AccessKit output**: Repeated
  `CardDragStarted` triggers maintain a single canonical `TargetingArcEntity`,
  and `sync_targeting_arcs` deterministically deduplicates manually spawned
  duplicates. Drops onto entities without `TargetableTag` fail closed and clear
  `TargetingSource::target_entity`. `TabletopInteractionLog` caps at
  `MAX_INTERACTION_LOG_LEN` (`128`). `build_card_a11y_node` emits deterministic
  AccessKit `Role::Button` labels, `Toggled`, selection, state description, and
  trait descriptions.
- **Canonical snapshot digests**: Independent headless apps receiving identical
  cards spawned in reversed order emit identical sorted `EcsTabletopSnapshot`
  records and identical `ecs_snapshot_digest` values. Non-finite physics heights
  quantize safely to `0` tenths of a millimeter in `export_ecs_snapshot`.

### `ef-bevy-table-3d` (45/45 passing)

- **Spell Stack Tower and token fan layout bounds**: `compute_spell_stack_poses`
  handles empty input, sanitizes non-finite anchors into
  `[-MAX_SAFE_WORLD_COORD, MAX_SAFE_WORLD_COORD]`, and caps storm overflow to
  the top `SPELL_STACK_MAX_VISIBLE_SLOTS` (`12`) items in LIFO order
  (`resolve_order == 1` at top). `enforce_swarm_badge_mesh_budget` enforces
  `MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M` (`64`) and `MAX_TOKEN_FAN_LAYERS` (`5`),
  preserving the full 5-layer fan on the largest stack.
- **Non-finite transform and FX math clamping**: `sanitize_finite_f32`,
  `sanitize_finite_vec3`, `sanitize_world_coord`, `sanitize_dt_secs`,
  `wrap_phase_radians`, `advance_bounded_angle`, `ease_in_quad`, `ease_out_expo`,
  `sample_targeting_arc` (clamped to `4..=256` segments, finite interior points,
  mid-arc clearance above `0.42` m), `ShockwaveRingSpec`, `sample_commander_halo`,
  and `sample_holo_crystal` remain strictly finite under `NaN`/`INFINITY` inputs
  and honor `reduced_motion`.
- **Combat lunge and swarm badge sanitization**: `CombatLungeState` handles
  non-finite `origin`/`target`/`dt`, snaps immediately under `reduced_motion`,
  and emits its apex impact exactly once. `SwarmBadgeAdapter` normalizes
  non-ASCII/empty badges to pure-ASCII fallbacks, clamps `display_instances` to
  `1..=SWARM_BADGE_MAX_DISPLAY_INSTANCES` (`5`), and
  `sync_swarm_badge_adapters_to_clusters` repairs non-finite `Transform`
  translation, scale, and rotation in-place while promoting standalone entities.
- **Deterministic clarity transitions**: Two independent headless apps ingest
  the same `ArenaTableLayoutFrame`, transition to `TacticalFlatOverlay` within
  `DEFAULT_CLARITY_TRANSITION_SECS` (`0.15` s), converge to
  `is_flat_tactical(TACTICAL_GHOST_MAX_OPACITY)`, conserve exact token counts in
  `BudgetTelemetryResource`, and match identically across `SwarmClusterTransform`,
  `ClarityTransitionState`, `CommanderCameraRig`, `BudgetTelemetryResource`, and
  `VfxTriggerQueue`.

## Resolved Gaps (G141.77)

1. `ef-bevy-ecs-tabletop::step_card_physics_and_transforms` now recovers
   non-finite `translation.x`, `translation.y`, `translation.z` (to `0.0`), and
   `scale` (to `Vec3::ONE`) in addition to `rotation`.
2. `ef-bevy-ecs-tabletop::TargetingArcEntity::new` now clamps `sample_count` to
   `MAX_ARC_SAMPLES` (`256`) at construction time.
3. `ef-bevy-table-3d::compute_camera_pose` now sanitizes non-finite
   `world_focus_hint` components via `sanitize_finite_vec3` before computing
   `(eye, look_at)` for `ActiveSeat` and `InspectCard`.
4. `ef-bevy-ecs-tabletop::ecs_snapshot_digest` reuses
   `ef_commander_live_session::fnv1a_64` (already shared, not duplicated
   locally).

## Verification Gates

- `cargo fmt -p ef-bevy-ecs-tabletop -p ef-bevy-table-3d -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-bevy-ecs-tabletop -p ef-bevy-table-3d --all-targets -- -D warnings`: PASS (0 warnings, 0.75s)
- `cargo test -j 2 --offline --locked -p ef-bevy-ecs-tabletop -p ef-bevy-table-3d --lib --tests`: PASS (`89/89`)
  - `ef-bevy-ecs-tabletop`: `44/44` (lib `0`, `ecs_tabletop_tests` `30`,
    `g140_bevy_ecs_tabletop_audit_tests` `4`,
    `g140_bevy_ecs_tabletop_qa_tests` `4`, `g141_bevy_ecs_tabletop_qa` `4`,
    `tabletop_pool_and_batch_sync_bounds_tests` `2`)
  - `ef-bevy-table-3d`: `45/45` (lib `5`, `fx_polish_tests` `7`,
    `g140_bevy_table_3d_audit_tests` `4`, `g140_bevy_table_3d_qa_tests` `3`,
    `g141_bevy_table_3d_qa` `4`, `gemcut_bridge_tests` `3`, `scene_3d_pbr` `0`,
    `swarm_badge_3d_bridge` `1`, `table_slot_and_orbit_bounds_tests` `2`,
    `tabletop_runtime` `16`)
- `python3 scripts/check_wall.py`: PASS (`3579 file(s) scanned, 0 violations`)
