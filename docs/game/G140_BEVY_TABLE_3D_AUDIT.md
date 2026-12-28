# G140 Bevy Table 3D Audit

## Scope

Audited all 11 source files under `crates/ef-bevy-table-3d/src/`:

- `lib.rs`, `components.rs`, `fx_math.rs`, `gemcut_bridge.rs`, `plugin.rs`, `resources.rs`, `rig_binding.rs`, `scene_3d.rs`, `swarm_bridge.rs`, `systems.rs`, `table_slot_and_orbit_bounds.rs`
- Checked non-finite float propagation, bounds/OOM caps, `.unwrap()`/`.expect()`/`panic!`, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani harness integrity.

## Findings and Fixes

1. **Pure-ASCII cleanup across `src/*.rs`** (`components.rs`, `fx_math.rs`, `scene_3d.rs`):
   - Replaced `U+00D7` (`x`), `U+00B1` (`+/-`), and 11 `U+2014` em-dash typeline separators (`-`) so all 11 `src/*.rs` files are 100% pure ASCII.
2. **Removed production `.expect()`** (`scene_3d.rs`):
   - Replaced `.expect("preservation cyan stellaron crystal material inserted")` in `setup_tabletop_3d_scene` with `.unwrap_or_else(...)` constructing the fallback material cleanly.
3. **Non-finite math guards** (`resources.rs`, `fx_math.rs`, `systems.rs`):
   - Guarded `ease_out_cubic`, `lerp_3d`, and `distance_3d` against `NaN`/`Inf` inputs and overflows.
   - Sanitized `anchor` in `compute_spell_stack_poses` via `sanitize_world_coord`.
   - Guarded `mesh_opacity` and `elevation_scale` in `resolve_clarity_targets` via `sanitize_finite_f32`.
4. **Direct buffer scale validation** (`gemcut_bridge.rs`):
   - Added positive-finite `scale` validation inside `GemCrystalMeshBuffers::validate`.
5. **Saturating counters and mesh-budget sums** (`resources.rs`, `fx_math.rs`, `swarm_bridge.rs`, `systems.rs`):
   - Switched `VfxTriggerQueue::push` overflow math, `update_budget_telemetry` counters, `compute_cluster_positions` slot counter, and mesh-budget totals to saturating arithmetic.
6. **Verified clean**:
   - `#![forbid(unsafe_code)]` at crate root, zero `.unwrap()`/`panic!`/`unsafe` in production code, and both zero-escape `#[cfg(kani)]` harnesses in `table_slot_and_orbit_bounds.rs` remain intact.

## Verification

Added `crates/ef-bevy-table-3d/tests/g140_bevy_table_3d_audit_tests.rs` (4 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-bevy-table-3d -- --check`
- `cargo clippy -j 2 -p ef-bevy-table-3d --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-bevy-table-3d --lib --test g140_bevy_table_3d_audit_tests --test g140_bevy_table_3d_qa_tests --test table_slot_and_orbit_bounds_tests --test gemcut_bridge_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
