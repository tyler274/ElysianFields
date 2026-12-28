# G144 Path-Tracing, Tabletop GPU & Rig/Animation Deep Audit

## Scope

Target crates audited under branch `feat/g144-pathtrace-rig-anim-audit` (base `85fec836`):

1. `crates/ef-render-pathtrace`
2. `crates/ef-gpu-pathtrace-tabletop`
3. `crates/ef-vrm-summon-rig-bridge`
4. `crates/ef-rig-anim`

All source and test files preserve `#![forbid(unsafe_code)]`, pure ASCII, zero `Cargo.toml`/`Cargo.lock` edits, and zero external network access.

## Findings & Fixes

### `crates/ef-render-pathtrace`
- **`src/bvh.rs` (`Triangle::intersect`)**: Direct callers bypassed `BvhTree::intersect_ray`'s `ray.is_valid()` check, and non-finite triangle vertices or determinant overflow (`det == inf`, `inv_det == 0.0`) could emit false hits at `(t=0, u=0, v=0)`. Added explicit finiteness guards on `ray.is_valid()`, `max_t`, triangle vertices (`v0`, `v1`, `v2`), `det`, and `u`.
- **`src/restir.rs`, `src/upscaler.rs`, `src/budgets.rs`, `src/tiers.rs`, `src/neural_pt_style_lock.rs`**: Confirmed clean (non-finite PDF/radiance/jacobian/weight/guide guards, zero-escape reservoir validation, and pure-integer style-lock convex bounds).

### `crates/ef-gpu-pathtrace-tabletop`
- **`src/scene11_dlss5_neural_pt.rs` (`run_scene11_pass2_cpu`)**: `max_output_radiance` only checked `.is_nan()`, allowing `f32::INFINITY` to pass through as an unbounded clamp ceiling. Changed to `if uniforms.max_output_radiance.is_finite() { uniforms.max_output_radiance.max(0.001) } else { 64.0 }`, matching Pass 1.
- **`src/gpu_ctx.rs`, `src/report.rs`, `src/restir_reservoir_and_bounce_bounds.rs`, `src/scene9_tabletop.rs`, `src/scene10_hosiery_ii.rs`**: Confirmed clean (checked dimensions, overflow-safe VRAM tile-buffer math, finite uniform validation, and zero-leak arena accounting).

### `crates/ef-rig-anim`
- **`src/retarget.rs` (`sample_track_at`)**: Non-finite `time_secs` previously fell through `windows(2)` and returned `last.local_pose`. Added explicit `!time_secs.is_finite()` guard returning `keyframes[0].local_pose`.
- **`src/math.rs`, `src/skeleton.rs`, `src/blend_tree.rs`, `src/skeleton_joint_and_spring_clamp_bounds.rs`**: Confirmed clean (normalized quaternions, acyclic FK validation, blend-tree depth caps, and overflow-free `i64` spring integration with hard-stop velocity zeroing).

### `crates/ef-vrm-summon-rig-bridge`
- **`src/pmx_hair_contact.rs`**:
  - `Q4::slerp`: Guarded non-finite `t` (clamping finite `t` to `[0.0, 1.0]`) and near-zero/non-finite `sin_theta`.
  - `Q4::from_mat4`: Guarded non-finite input matrix and degenerate/non-finite square-root discriminants before dividing by `s`.
  - `GarmentDepthGrid::add_triangle`: Guarded non-finite projected bounds, non-finite determinant, and non-finite interpolated `z` depth writes.
  - `HairContactSolver::exact_gap_v3`: Guarded non-finite query points, non-finite determinant, and non-finite triangle gap outputs.
  - `HairContactSolver::advance_springs`: Stopped poisoning `self.last_state` with non-finite timestamps while preserving hitch-reset semantics.
  - `HairContactSolver::solve_back` / `solve_front`: Guarded non-finite skinned sample positions, depth gaps, and solver norms.
  - `HairContactSolver::apply_with_head_pose`: Filtered non-finite chest joint matrices to `M4::IDENTITY` so a poisoned chest transform cannot propagate `NaN` across all hair joints.
  - `audit_silhouette_gap`: Guarded non-finite camera config values and skipped triangles with non-finite coordinates.
  - `pmx_blueprint_to_summon_rig`: Validated `unit_scale_to_meters` for finiteness and positivity (matching `pmx_blueprint_to_scalp_and_flow`).
- **`src/any_hair_bridge.rs` (`AvbdHairDistanceConstraint::new`)**: Sanitized non-finite `stiffness` and `rest_length` to `0.0` so `f32::INFINITY` cannot leak into `penalty`.
- **`src/bone_index_and_spring_chain_bounds.rs`, `src/material.rs`, `src/rig.rs`, `src/timeline.rs`**: Confirmed clean.

## New QA Suites

- `crates/ef-render-pathtrace/tests/g144_pathtrace_audit_qa.rs`
- `crates/ef-gpu-pathtrace-tabletop/tests/g144_gpu_pathtrace_audit_qa.rs`
- `crates/ef-rig-anim/tests/g144_rig_anim_audit_qa.rs`
- `crates/ef-vrm-summon-rig-bridge/tests/g144_summon_rig_audit_qa.rs`
