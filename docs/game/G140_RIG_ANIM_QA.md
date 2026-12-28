# G140.214 QA Report: `ef-rig-anim`

- **Ticket**: `DAB-2552` (`[G140.214]`)
- **Branch**: `feat/g140-rig-anim-qa` (local commit only; not pushed)
- **Base**: `ef7152c7` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-rig-anim/tests/g140_rig_anim_qa_tests.rs`
  - `docs/game/G140_RIG_ANIM_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Skeleton hierarchy & cycle rejection | `skeleton_hierarchy_cycle_duplicate_and_depth_rejection` | Rejects empty skeletons (`EmptySkeleton`), duplicate slots (`DuplicateBone`), missing parents (`UnknownParent`), and 1-, 2-, and 3-node cycles (`CycleDetected`). `validate_bone_chain_depth_pure` enforces `0..=19` (`MAX_BONE_CHAIN_DEPTH == 19`). |
| Bone count, joint limits, spring & blend bounds | `bone_count_joint_limits_spring_and_blend_weight_bounds` | `HumanoidBone::ALL` and `standard_vrm_skeleton` expose exactly 19 slots round-tripping through `HumanoidSlot`. `JointAngleLimits::new` rejects inverted/out-of-range limits outside `[-3_142, 3_142]` mrad while `normalized()` guarantees `lo <= hi`. `step_spring_joint_pure` stays overflow-free under `i32::MAX`/`u16::MAX`, respects velocity cap `1_500` mrad/step, and zeroes outward velocity at hard stops. `Lerp1D` clamps non-finite `alpha` (`NaN`, `+Inf`) to `0.0` on overlapping bones. `UpperBodyMask` leaves lower-body bones (`Hips`) untouched even at `weight = 2.0`. |
| NaN/Inf pose rejection & safe math fallbacks | `nan_inf_pose_rejection_and_safe_math_fallbacks` | `standard_vrm_skeleton` falls back to `1.0` m on `NaN`, `+-Inf`, `0.0`, and negative scales. `Vec3::normalize` and `Quat::normalize`/`from_axis_angle` return `Vec3::ZERO`/`Quat::IDENTITY` on non-finite or degenerate inputs. `validate()` and `compute_world_poses()` fail closed with `NonFiniteTransform` on non-finite rest/local poses. `retarget_clip` rejects negative/non-finite durations, keyframe timestamps, poses, and zero hip height. |
| Determinism & JSON round-trip | `deterministic_fk_retarget_blend_and_json_roundtrip` | Repeated `retarget_clip` runs yield equal results with `max_quat_norm_err < 1e-5` and byte-identical JSON round-trip. `extract_cloth_collider_capsules` yields 8 deterministic finite positive-radius capsules. |

## Observed Behavior Notes (No `src/` Edits)

- **`Lerp1D` union rule**: For bones present only in `b` (not in `a`), `BlendTreeNode::Lerp1D` passes `b`'s pose through directly even when `alpha` clamps to `0.0` (`NaN` or `+Inf`).
- **`clamp01` non-finite mapping**: `math::clamp01` maps both `NaN` and `+-Inf` to `0.0` (so `+Inf` alpha evaluates as `0.0`, not `1.0`).
- **Digest surface**: `ef-rig-anim` does not expose a standalone hash digest function. Determinism is verified via exact struct equality and byte-identical `serde_json::to_string` round-trips.

## Offline Gate Results

- `cargo fmt -p ef-rig-anim -- --check`: PASS
- `cargo clippy -j 2 -p ef-rig-anim --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-rig-anim --offline --locked`: PASS
- `cargo test -j 2 -p ef-rig-anim --offline --locked`: PASS (14/14: `lib` 0, `bevy_plugin_tests` 0, `g140_rig_anim_qa_tests` 4, `rig_anim` 8, `skeleton_joint_and_spring_clamp_bounds_tests` 2, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3189 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
