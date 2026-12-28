# Aha 120 Hz Shoulder-Drape Hair-Contact Solver and PMX Bevy Bridge

## 1. Overview

`crates/ef-vrm-summon-rig-bridge` bridges the proven 120 Hz shoulder-drape
hair-contact solver and pure-data PMX rig conversion pipeline into Bevy `0.20.1`
tabletop and Stage3D summon entities (`DAB-1860` / G98.6).

All new modules are pure Rust (`#![forbid(unsafe_code)]`),
`wasm32-unknown-unknown`-clean, pure ASCII, and add zero external crate
dependencies beyond the existing internal workspace crate
`ef-hoyo-model-catalog`.

## 2. 120 Hz Shoulder-Drape Hair-Contact Solver

Implemented in `crates/ef-vrm-summon-rig-bridge/src/pmx_hair_contact.rs`:

- **Separate 1 mm front and rear torso depth grids**:
  `GarmentDepthGrid` rasterizes stationary torso triangles in chest-local space
  at `1 mm` resolution (`HAIR_GRID_CELL_M = 0.001`, `401 x 321` cells starting
  at `y = 1.10 m`), excluding movable ornaments weighted to rear hair links.
- **Front hole flood-fill**:
  `finish_front_flood_fill` runs a breadth-first fill extending nearby valid
  front depths across collar and seam gaps so front rays never fall through to
  the back of the coat.
- **Shoulder-edge depth taper**:
  `soften_edges` runs forward and backward sweeps along both grid axes, capping
  depth drop to at most `1.5 mm/mm` (`SHOULDER_EDGE_SLOPE_MM_PER_MM = 1.5`) so
  samples do not snap abruptly when crossing a shoulder edge.
- **Shared-pivot forked-lock rotation**:
  Hair links rotate strictly about their parent pivots (including shared pivots
  above forked front locks), preserving exact segment lengths and attachment.
  The solver never shifts individual vertices to hide a gap.
- **Lower-cascade gravity blend**:
  Rear links below collar height `1.32 m` (`LOWER_CASCADE_COLLAR_HEIGHT_M`)
  carry at most `4%` (`LOWER_CASCADE_MAX_HEAD_BLEND = 0.04`) of skull rotation,
  preserving gravity drape down the back while keeping upper nape links coupled
  to head motion. Rear contact only pushes outward; it never pins hair to the
  back.
- **Fixed 120 Hz damped springs and hitch reset**:
  `advance_springs` integrates at fixed `120 Hz` (`HAIR_SOLVER_STEP_MS =
  1000.0 / 120.0`). Any timestamp gap over `100 ms` (`HAIR_GAP_RESET_MS`),
  negative delta, or abrupt rotation jump resets spring offsets and angular
  velocity cleanly to prevent hitches from exploding.
- **Exact triangle-level final pass**:
  Front passes `0..6` gently pull lifted chest sections toward the coat, all
  passes push penetrations outward, and final passes `16..24` query the local
  `10 x 10 mm` triangle tile index to resolve residual edge penetrations to
  `1 mm` clearance.

## 3. Deterministic Silhouette Gap Auditor

`audit_silhouette_gap` projects posed torso and hair-lock triangles onto chest
scanlines (default rows `360..470`, oblique camera yaw `0.95 rad`, scale
`1125 px/m`) and measures per-row background gap pixels between the rightmost
torso edge and leftmost hair lock edge.

Pass rule:

- Covered rows must be non-zero.
- A gap strictly wider than `3 px` (`GAP_AUDIT_THRESHOLD_PX = 3`) must NOT
  persist for `10` or more consecutive rows (`GAP_AUDIT_MAX_CONSECUTIVE_ROWS =
  10`).

## 4. PMX to Tabletop / Stage3D Summon Rig Bridge

`pmx_blueprint_to_summon_rig` converts `ef_hoyo_model_catalog::BevyRigBlueprint`
into a validated pure-data `PmxSummonRigDescriptor`:

- Automatically normalizes tall MMD source units (`> 3.5` height units) to
  approximately `1.65 m` when `unit_scale_to_meters` is `None`.
- Strips stencil and VFX helper submesh slots (`FaceStencil`, `EyeHighlight`,
  `Face_Mask`, `Effect_01`, `Effect_05`, and matching mask/effect passes),
  recording each stripped slot and its `HelperStripReason`.
- Extracts clean bindings for:
  - `HairChain` (`hair_chains`)
  - `SkirtCloth` (`skirt_cloth`)
  - `GarterStrap` (`garter_straps`)
  - `SoftTissueJiggle` (`soft_tissue_jiggle`)
  - `HosieryStockings` (`hosiery_stockings`)
  - `AbyssalVoid` (`abyssal_void_materials`)
- Builds and validates a `VrmSummonBinding` compatible with the existing Bevy
  `0.20.1` `VrmSummonRigRegistry`.

## 5. Bevy 0.20.1 FixedUpdate Wiring

With `--features bevy-plugin`, `VrmSummonRigBevyPlugin` configures
`Time::<Fixed>::from_hz(120.0)` and registers `step_pmx_hair_contact_fixed` in
`FixedUpdate` under `PmxHairContactSystemSet::StepHairContact`.

Attach `PmxHairContactComponent::from_solver(solver, palette_len)` to any
summoned character entity to step the 120 Hz solver deterministically and record
aggregate ticks, active entities, and hitch resets in
`PmxHairContactMetricsResource`.

## 6. Clean-Room & Spoiler-Firewall Hygiene

- Zero `.pmx`, `.png`, `.glb`, or third-party binary model files are committed.
- Real offline PMX conversion QA reads strictly from
  `/home/luluco/code/hoyoverse-model-mirror/` and skips gracefully when the
  mirror is absent.
- All files and docs are pure ASCII and free of future-volume spoiler names.

## 7. Verification Commands

Run inside the repository nix shell with bounded memory:

```bash
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo fmt -p ef-vrm-summon-rig-bridge -- --check
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo clippy --offline -j 2 -p ef-vrm-summon-rig-bridge --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo clippy --offline -j 2 -p ef-vrm-summon-rig-bridge --features bevy-plugin --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-vrm-summon-rig-bridge
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo test --offline -j 2 -p ef-vrm-summon-rig-bridge --features bevy-plugin
```
