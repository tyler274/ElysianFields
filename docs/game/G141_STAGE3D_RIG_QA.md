# G141 QA: Stage3D Core and Rig Animation

## Scope

Targeted QA integration tests covering `ef-rig-anim` and `ef-stage3d-core`
without modifying runtime code or manifests.

## Tests Added

1. `crates/ef-rig-anim/tests/g141_stage3d_rig_qa.rs` (3 tests):
   - `skeleton_fk_and_cloth_collider_capsules_stay_finite_across_120hz_playback`:
     validates the 19-bone VRM skeleton, samples `build_stage3d_beat_clip`
     across 120 ticks (`dt = 1/120 s`), verifies FK world poses and cloth
     collider capsules stay finite and positive-radius, and confirms exact
     replay determinism.
   - `non_finite_and_huge_sample_times_and_blend_weights_clamp_safely`:
     exercises `sample_clip` and `evaluate_blend_tree` (`Lerp1D` and
     `UpperBodyMask`) with `NaN`, `+Inf`, `-Inf`, `-100.0`, and `1.0e20`, plus
     deep trees exceeding `MAX_BLEND_TREE_DEPTH`.
   - `integer_joint_and_spring_bounds_hold_under_extreme_inputs`:
     verifies `validate_bone_chain_depth_pure` (`19` ok, `20` rejected),
     `JointAngleLimits` error guards, and 120-tick `step_spring_joint_pure`
     stability under `i32::MIN`/`i32::MAX` targets/velocities and `u16::MAX`
     stiffness/damping with zero outward velocity at hard stops.

2. `crates/ef-stage3d-core/tests/g141_stage3d_qa.rs` (2 tests):
   - `cue_timeline_monotonic_ordering_and_stem_polyphony_fail_closed`:
     verifies empty/monotonic/`u64::MAX` cue windows, inverted and regressing
     cue rejections, stem gain clamping (`0..=10_000` bps), and polyphony cap
     acquire/release overflow and underflow guards (`1..=16`).
   - `vrm_expression_pose_mapping_sanitizes_extreme_hints_deterministically`:
     verifies `map_beat_to_vrm_pose` determinism and `[0.0, 1.0]` finite weight
     clamping under `NaN`, `99.0`, and `-4.0` blendshape hints and `intensity = 255`.

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-stage3d-core -p ef-rig-anim -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-stage3d-core -p ef-rig-anim --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-stage3d-core -p ef-rig-anim --lib --tests`: PASS (39/39 total: `ef-rig-anim` 21/21, `ef-stage3d-core` 18/18)
- `python3 scripts/check_wall.py`: PASS (3521 files scanned, 0 violations)
