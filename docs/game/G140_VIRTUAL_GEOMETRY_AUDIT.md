# G140.346 Virtual Geometry Audit

## Scope

Audited and hardened `crates/ef-virtual-geometry/src/` (8 files, 3401 lines total post-fix):

- `cluster_lod_and_triangle_budget_bounds.rs`
- `cut.rs`
- `dag.rs`
- `far_field.rs`
- `lib.rs`
- `meshlet_live.rs`
- `pool.rs`
- `skinned.rs`

Branch: `feat/g140-virtual-geometry-audit` (base `031056d1`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **`crates/ef-virtual-geometry/src/cut.rs`** (`CameraView::projected_error_px`, `is_cone_backfacing`)
   - `projected_error_px` previously only checked `error_world <= 0.0`, allowing `NaN`, `INFINITY`, `NEG_INFINITY`, invalid `near_plane`/`fov_y_radians`, non-finite `raw_dist`, or overflowing `error_world * proj_factor / dist` to propagate non-finite screen-space error values.
   - Added finiteness and positivity guards for `error_world`, `self.near_plane`, `self.fov_y_radians`, `raw_dist`, and the final `result` (returning `0.0` when invalid/non-finite).
   - `is_cone_backfacing` previously only checked `dist <= sphere.radius`, which evaluates to `false` on `NaN` distance only accidentally after computing `projected`; added explicit `!dist.is_finite()` guard so non-finite distances fail closed to `false` (not culled).

2. **`crates/ef-virtual-geometry/src/far_field.rs`** (`build_far_field_plan`, `finite_voxel_coord`)
   - Replaced `let inv = 1.0 / threshold.voxel_cell_size; (cluster.bounds.center[i] * inv).floor() as i32` with `finite_voxel_coord(coord, threshold.voxel_cell_size)`.
   - `finite_voxel_coord` returns `0` for non-finite coordinates or invalid `cell_size <= 0.0`, divides directly (`coord / cell_size`) to avoid reciprocal overflow/underflow amplification, and clamps/saturates cleanly to `[i32::MIN, i32::MAX]`.

3. **`crates/ef-virtual-geometry/src/pool.rs`** (`ClusterResidencyPool::request_cluster`)
   - Replaced truncating `(arena_handle.byte_offset / CLUSTER_PAGE_BYTES) as u32` with `u32::try_from(...)`.
   - On overflow, frees `arena_handle` and returns `Err(VirtualGeometryError::PoolOffsetOverflow)`.

4. **Static Checks**
   - Verified zero non-ASCII bytes and zero `unsafe` blocks across all 8 `src/*.rs` files.
   - Verified `.expect()` usage is restricted to showcase and `#[cfg(test)]` contexts.

## Regression Tests

Added `crates/ef-virtual-geometry/tests/g140_virtual_geometry_audit_tests.rs` (2 tests):

- `camera_projected_error_and_cone_cull_reject_non_finite_values`: exercises `NaN`, `INFINITY`, `NEG_INFINITY`, negative, and `f32::MAX` inputs to `projected_error_px`, non-finite centers in `is_cone_backfacing`, `CameraView::validate`, and `select_lod_cut` error threshold validation.
- `pool_bounds_and_far_field_threshold_fail_closed`: verifies zero-capacity pool rejection, zero/oversized cluster requests, page alignment, `checked_slice_range` overflow/bounds rejection, end-of-frame arena conservation, and invalid/inverted `FarFieldThreshold` validation.

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-virtual-geometry -- --check`: PASS
- `cargo clippy -j 2 -p ef-virtual-geometry --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 4.87s)
- `cargo test -j 2 -p ef-virtual-geometry --lib --test g140_virtual_geometry_audit_tests --offline --locked`: PASS
  - `src/lib.rs` unit tests: 19 passed; 0 failed; 0 ignored (0.02s)
  - `tests/g140_virtual_geometry_audit_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
- `python3 scripts/check_wall.py`: PASS (`3291 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`)
