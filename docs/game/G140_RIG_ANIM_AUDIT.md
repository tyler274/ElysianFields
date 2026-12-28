# G140 Audit: `ef-rig-anim`

- **Crate**: `crates/ef-rig-anim`
- **Branch**: `feat/g140-rig-anim-audit`
- **Scope**: `src/` hardening + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **`wrap_angle_pi` non-termination & `Inf` speed leak (`src/retarget.rs`)**:
   - `wrap_angle_pi` previously looped with `while a > PI { a -= TAU; }` / `while a < -PI { a += TAU; }`, which hangs indefinitely on `f32::INFINITY` / `f32::NEG_INFINITY` or huge finite angles where subtracting `TAU` loses precision.
   - Replaced with constant-time `.rem_euclid(TAU)` with finiteness guards returning `0.0` on non-finite input.
   - Guarded `compute_root_motion` speed ratio (`dist / dt`) with `.is_finite()` and `dt.is_finite()` so extreme displacements cannot leak `Inf` into `RootMotionDelta::max_speed_mps`.

2. **Unbounded blend-tree recursion & `NaN` capsule radius (`src/blend_tree.rs`)**:
   - Added `pub const MAX_BLEND_TREE_DEPTH: usize = 32;` and bounded `evaluate_blend_tree` so deeply nested deserialized `BlendTreeNode` graphs cannot overflow the stack.
   - Guarded `skeleton.proportions().total_height` in `extract_cloth_collider_capsules` with `.is_finite()` (falling back to `1.0` instead of propagating `NaN` / `Inf` into capsule radii and head endpoints).

3. **Non-finite time-stepping guards (`src/bevy_plugin.rs`, static audit; feature-gated)**:
   - Guarded `t.delta_secs()`, `rig.playback_speed`, and `rig.time_secs` updates in `evaluate_humanoid_rig_system` with `.is_finite()` so `f32::INFINITY` delta times or corrupt speeds cannot poison playback cursors.

4. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - All 7 `src/*.rs` files are pure ASCII with zero production `unwrap()` / `expect()` / `panic!` calls and zero forbidden spoiler tokens or absolute paths.
   - Zero new local hash helpers.
   - Both unconditional zero-escape `#[cfg(kani)]` harnesses in `skeleton_joint_and_spring_clamp_bounds.rs` remain untouched.

## Verification

Added `crates/ef-rig-anim/tests/g140_rig_anim_audit_tests.rs` (4 tests) covering blend-tree recursion caps, extreme retarget speed/yaw finiteness, `NaN`-height capsule safety, and pure-ASCII / spoiler-safe bone and clip identifiers.
