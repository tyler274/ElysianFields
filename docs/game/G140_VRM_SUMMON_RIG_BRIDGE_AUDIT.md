# G140.539 Audit Report: `ef-vrm-summon-rig-bridge`

## Scope

Deep code, logic, security, and clean-room audit of
`crates/ef-vrm-summon-rig-bridge`:
- Inspected all 10 source files under `src/` (`lib.rs`, `error.rs`,
  `bone_index_and_spring_chain_bounds.rs`, `report.rs`, `timeline.rs`,
  `rig.rs`, `material.rs`, `bevy_plugin.rs`, and targeted indexing/bounds
  sections of `any_hair_bridge.rs` and `pmx_hair_contact.rs`).
- Both existing zero-escape Kani harnesses in
  `src/bone_index_and_spring_chain_bounds.rs` left intact.
- Pure-Rust, `#![forbid(unsafe_code)]`, default features only.

## Findings and Fixes

1. **HIGH - Missing `joint_indices`/`joint_weights` bounds checks**
   (`src/pmx_hair_contact.rs`):
   - `HairContactSolver::from_blueprint` checked `vi < positions.len()` before
     unconditionally indexing `blueprint.mesh.joint_indices[vi]` and
     `blueprint.mesh.joint_weights[vi]`, risking a panic on malformed PMX meshes.
   - Fix: verify `vi < joint_indices.len()` and `vi < joint_weights.len()` in
     the hair-sample loop and use `.get(vi)` in the body-triangle filter loop.

2. **MEDIUM - Non-finite triangle guard in `GarmentDepthGrid::add_triangle`**
   (`src/pmx_hair_contact.rs`):
   - Reject any triangle containing `NaN` or infinite coordinates up front
     before computing grid bounds.

3. **MEDIUM - `u64` overflow safety in `build_lifecycle_beats`**
   (`src/timeline.rs`):
   - Widened `(total_duration_ms * 30) / 100` (and 20%) intermediates to `u128`
     and replaced `+` / `sum` with `saturating_add` / `saturating_sub`.

4. **LOW - Pure-ASCII compliance** (`src/rig.rs`):
   - Replaced U+2013 en-dash in doc comment with ASCII `-` so all 10 `src/*.rs`
     files are 100% pure ASCII.

## Non-Blocking Observations

- `report.rs` uses `.expect(...)` strictly inside the deterministic showcase
  wrappers `run_vrm_summon_rig_showcase` and `run_vrm_summon_rig_showcase_json`.
  Fallible callers can use `try_run_vrm_summon_rig_showcase`.

## Verification

- Regression tests added in
  `tests/g140_vrm_summon_rig_bridge_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
