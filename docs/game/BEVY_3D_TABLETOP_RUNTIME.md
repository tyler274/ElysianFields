# Bevy 3D Tabletop Runtime (`ef-bevy-table-3d`)

Headless Bevy `0.20.1` ECS runtime connecting Beyond-Arena layout frames
(`ef-arena-table-ux`) to animated humanoid rig contracts (`ef-rig-anim`),
Path aura / summon VFX bindings (`ef-vfx-summon`), instant 150 ms tactical
clarity toggles, damped 1v1 and 4-player Commander camera framing, and live
3D density budget enforcement.

The crate uses zero GPU renderer dependencies so the entire ECS
simulation compiles identically on native hosts and `wasm32-unknown-unknown`.

## Architecture Overview

```text
ArenaTableLayoutFrame (ef-arena-table-ux)
          │
          ▼
  PendingTableFrame (Resource)
          │
          ▼
 ┌────────────────────────────────────────────────────────┐
 │ Tabletop3dRuntimePlugin (Update schedule, .chain())    │
 │                                                        │
 │  1. sync_arena_frame_to_ecs                            │
 │     ├─ spawn new clusters / update existing entities   │
 │     ├─ detect split clusters → split_anim_progress=0   │
 │     ├─ despawn removed/conceded clusters (0 orphans)   │
 │     └─ emit TabletopSyncEvent → Bus + VfxTriggerQueue  │
 │  2. ApplyDeferred                                      │
 │  3. advance_clarity_transition (150 ms cubic ease-out) │
 │  4. step_hero_rig_and_camera (clip clock + damping)    │
 │  5. update_budget_telemetry (hero/total/token counts)  │
 └────────────────────────────────────────────────────────┘
```

Explicitly inserting `ApplyDeferred` immediately after
`sync_arena_frame_to_ecs` guarantees that `advance_clarity_transition`,
`step_hero_rig_and_camera`, and `update_budget_telemetry` observe spawned and
despawned entities on the exact same `app.update()` tick.

## ECS Components

| Component | Key Fields | Purpose |
| --- | --- | --- |
| `Card3dEntity` | `object_id`, `cluster_id`, `lod_tier`, `path_aura_id` | Identity, budget-allocated LOD tier (`Hero3dFull`, `HologramBust3d`, `TacticalCardSlab`, `GhostSilhouette`), and Path VFX tag. |
| `HeroRigController` | `anim_clip`, `clip_time_secs`, `cloth_hair_lod_active`, `vfx_aura_active`, `rig_priority_score` | Active animation clip cursor, secondary cloth/hair LOD flag, aura activation gate, and priority score. |
| `SwarmClusterTransform` | `cluster_id`, `count`, `badge_label`, `current_pos`/`target_pos`, `current_elevation`/`target_elevation`, `current_opacity`/`target_opacity`, `split_anim_progress` | Interpolated world coordinates, elevation/opacity clarity curve state, exact represented token count, and split slide progress. |

## ECS Resources & Events

| Type | Role |
| --- | --- |
| `PendingTableFrame(Option<ArenaTableLayoutFrame>)` | Single-slot frame ingestion mailbox drained by `sync_arena_frame_to_ecs`. |
| `ClarityTransitionState` | Tracks `active_mode`, normalized `progress` (`0.0..=1.0`), and `transition_duration_secs` (default `0.15` s / `150` ms). |
| `CommanderCameraRig` | Smoothly damped eye/look-at rig across `Duel1v1Vertical` and `CommanderAdaptiveSeats` viewports. |
| `BudgetTelemetryResource` | Serializable snapshot of `active_entities`, `hero_3d_count`, `total_3d_count`, budget caps, `budget_ok`, `total_tokens_represented`, and `sync_ticks`. |
| `RuntimeTimeStep` | Fixed deterministic frame delta (`dt_secs`, default `1/60` s) enabling reproducible headless ticks without wall-clock dependencies. |
| `TabletopClusterIndex` | `BTreeMap<u64, ClusterSyncMeta>` cache enabling `O(N)` diffing, split-source detection, and orphan-free despawning. |
| `TabletopSyncEvent` / `VfxTriggerQueue` | Dual output emitted as a Bevy `Message` and retained in a bounded queue (`max_retained = 256`) covering spawns, splits, despawns, clarity toggles, clip changes, Path aura bindings, summon triggers, and camera retargets. |

## 150 ms Clarity Transition Curve

Toggling `Tab` / `V` cycles `Cinematic3d -> CombatFocus3d -> TacticalFlatOverlay`.

When `frame.clarity_mode` changes:

1. `ClarityTransitionState::begin_transition` resets `progress` to `0.0`.
2. Each tick advances `progress` linearly by `dt / transition_duration_secs` (default `0.15` s).
3. A cubic ease-out curve `e(t) = 1 - (1 - t)^3` drives incremental updates:

```text
step_alpha = (e(t_next) - e(t_prev)) / (1 - e(t_prev))
value     += (target - value) * step_alpha
```

Because `step_alpha` rescales each increment against the remaining span, every
entity follows the exact same eased curve across variable or fixed timesteps
without storing per-entity start snapshots, snapping cleanly when `progress >= 1.0`.

| Mode | Elevation Target | Opacity Target | VFX Aura |
| --- | --- | --- | --- |
| `Cinematic3d` | `1.0` (hero), `0.72` (bust), `0.18` (slab) | `1.0` (hero), `0.92` (bust), `0.90` (slab) | Active for 3D entities |
| `CombatFocus3d` | Focal `1.0` / `0.75`, background `0.55` / `0.40` | Focal `1.0` / `0.95`, background `0.65` / `0.58` | Active for 3D entities |
| `TacticalFlatOverlay` | `0.0` (exact) | `<= 0.25` (`TACTICAL_GHOST_MAX_OPACITY`) | Disabled |

## 1v1 & 4-Player Commander Camera Rig

`compute_camera_pose` produces distinct framing for `Duel1v1Vertical` and
`CommanderAdaptiveSeats` across all five `CameraFocusTarget` variants:

| Focus Target | `Duel1v1Vertical` `(eye, look_at)` | `CommanderAdaptiveSeats` `(eye, look_at)` |
| --- | --- | --- |
| `Overview` | `([0, 9.5, 11.0], [0, 0, 0])` | `([0, 12.0, 13.5], [0, 0, -0.5])` |
| `ActiveSeat(id)` | Offset from seat anchor `(z = ±3.0)` | Offset from 4-seat anchor `(±4.8, -4.4, +4.0)` |
| `CombatLane` | `([0, 5.5, 6.0], [0, 0.2, 0])` | `([0, 6.4, 7.2], [0, 0.25, 0])` |
| `StackCenter` | `([2.0, 4.6, 5.8], [0, 1.2, 0])` | `([2.4, 5.2, 6.6], [0, 1.4, 0])` |
| `InspectCard(id)` | `card_pos + [0, 2.6, 3.2]` | `card_pos + [0, 2.6, 3.2]` |

Framing updates apply framerate-independent exponential damping:

```text
alpha = 1 - exp(-damping * dt)   // default damping = 10.0
```

Coordinates settle cleanly to target once squared distance falls below `1e-6`.

## Rig & VFX Binding Contracts

### `ef-rig-anim`

- `rig_clip_spec(AnimClipState)` maps every gameplay clip (`SummonEntry`, `Idle`,
  `CastChannel`, `AttackStrike`, `BlockBrace`, `TakeHit`, `UltimateBurst`,
  `DestructionDissolve`) to a canonical clip name, duration, loop mode, primary
  `HumanoidBone`, and lift amplitude.
- `sample_table_rig_pose(clip, time_secs)` constructs a procedural
  `AnimationClip` and evaluates a deterministic `PoseFrame` through
  `ef_rig_anim::sample_clip`.
- Switching `AnimClipState` inside `sync_arena_frame_to_ecs` resets
  `clip_time_secs` to `0.0` and emits `TabletopSyncEvent::AnimClipChanged`.

### `ef-vfx-summon`

- `build_vfx_aura_binding(path_aura_id, clip)` pairs the permanent's Path tag
  with an initial `SummonPhase` (`CircleIgnite`, `BossRoar`, `HologramRise`, or
  `TabletopReturn`) and an HDR-safe `LinearColorRgba` tint preview.
- `Tabletop3dRuntimePlugin` does **not** re-register `ActiveSummons` or
  `SummonVfxPlugin` internally, so host applications can compose
  `(Tabletop3dRuntimePlugin, SummonVfxPlugin)` without duplicate systems.

## 1,000-Token Swarm ECS Profile

Under a constrained `Board3dBudget { max_hero_3d_models: 8, max_total_3d_entities: 20 }`,
a 1,250-permanent board (1,000 identical Goblin tokens + 200 Soldier tokens + 50
unique creatures across 4 Commander seats) produces:

- `active_entities = 52` (2 swarm champions + 50 unique creatures)
- `hero_3d_count = 8` (`<= max_hero_3d_models`)
- `total_3d_count = 20` (`<= max_total_3d_entities`)
- `total_tokens_represented = 1,250` (exact conservation)
- `budget_ok = true`

Cluster splits (`split_cluster`) automatically set `split_anim_progress = 0.0`
on the newly peeled sibling cluster, start its `current_pos` at the parent
cluster's position, ease outward over `0.25` s, emit
`TabletopSyncEvent::ClusterSplit`, and preserve the exact total permanent count.

## Verification

Run the offline check suite for this crate:

```bash
cargo fmt -p ef-bevy-table-3d -- --check
cargo clippy -p ef-bevy-table-3d --all-targets --offline -- -D warnings
cargo test -p ef-bevy-table-3d --offline
cargo clippy -p ef-bevy-table-3d --target wasm32-unknown-unknown --offline -- -D warnings
```
