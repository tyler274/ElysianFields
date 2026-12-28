# G143.11 VRM Stage, Summon Rig Bridge, and Character Materials QA

## Summary

Audited and added targeted regression suites across:

- `crates/ef-vrm-stage` (`tests/g143_vrm_stage_qa.rs`, 3 tests)
- `crates/ef-vrm-summon-rig-bridge` (`tests/g143_summon_rig_bridge_qa.rs`, 3 tests)
- `crates/ef-hsr-character-materials` (`tests/g143_character_materials_qa.rs`, 3 tests)

## Bug Fixed

- **`crates/ef-vrm-summon-rig-bridge/src/pmx_hair_contact.rs` (`GarmentDepthGrid::depth`)**:
  - Previously, passing a `NaN` coordinate to `GarmentDepthGrid::depth` allowed `NaN` to escape `f32::clamp`, producing `NaN` from bilinear interpolation instead of the empty-cell sentinel (`-1.0`).
  - Added finite-input checks on both `p` and projected `(fx, fy)` returning `-1.0` when non-finite, matching `GarmentDepthGrid::new` and `add_triangle`.

## Coverage Added

- **`ef-vrm-stage`**: `map_beat_to_vrm_pose` clamping on `NaN`/`Inf`/out-of-range ARKit blendshape hints; `VoiceboxEndpoint::parse_loopback` case/IPv6/multi-port/sign rejections; `build_voicebox_cue_request` fallback priority, `UnknownSpeaker`, and `DistributionProfile::Commercial` blocking; `StageTheaterController` `NoActiveAct`, pause freeze, and completed-state idempotence; pure camera/light-pool edge bounds.
- **`ef-vrm-summon-rig-bridge`**: `GarmentDepthGrid::depth` non-finite sentinel regression; `HairContactSolver::advance_springs` non-finite/zero quaternion and timestamp hitch-reset safety; `validate_spring_bone_chain` empty/overflow/non-finite/negative radius rejections; `compute_spawn_transform` yaw wrap, clamp flags, and non-finite rejection; `preview_spring_bone_hair_sim` finiteness; pure bone/spring-node/damping/rig-cap bounds; `validate_material_table` rule/bounce/empty rejections; `evaluate_hosiery_material` non-finite stretch guard; choreography skip-mode, tamper digest, and showcase digest determinism.
- **`ef-hsr-character-materials`**: `CharacterMaterialPreset::validate` and `CalibrationVariantPreset::validate` rejections for non-finite abyssal, skindentation, hosiery, and zero-mass jiggle inputs; `ReferenceGarmentPbrPreset::validate` rejections across denier, garter (including disabled non-zero tension), clear-vinyl non-metallic rule, pleated skirt cap, and metallic hardware bps; `bind_extraction_to_preset` / `bind_extraction_auto` known vs fallback behavior; diagonal-pitch garter wrap clamping and finite centerline checks; pure-ASCII slugs/display names and deterministic JSON serialization.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-vrm-stage -p ef-vrm-summon-rig-bridge -p ef-hsr-character-materials -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-vrm-stage -p ef-vrm-summon-rig-bridge -p ef-hsr-character-materials --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-vrm-stage -p ef-vrm-summon-rig-bridge -p ef-hsr-character-materials --lib --tests`: PASS (`86/86`)
  - `ef-hsr-character-materials` (`20/20`): `lib` 0, `g140_hsr_character_materials_audit_tests` 3, `g140_hsr_character_materials_qa_tests` 3, `g143_character_materials_qa` 3, `hsr_materials_presets_tests` 8, `reference_garment_pbr_tests` 3
  - `ef-vrm-stage` (`20/20`): `lib` 0, `g140_vrm_stage_audit_tests` 3, `g140_vrm_stage_qa_tests` 3, `g143_vrm_stage_qa` 3, `stage_camera_and_light_bounds_tests` 2, `vrm_stage_theater` 9
  - `ef-vrm-summon-rig-bridge` (`46/46`): `lib` 0, `any_hair_bridge_tests` 5, `bevy_plugin_tests` 0, `bone_index_and_spring_chain_bounds_tests` 3, `g140_vrm_summon_rig_bridge_audit_tests` 2, `g140_vrm_summon_rig_bridge_qa_tests` 3, `g141_vrm_rig_qa` 3, `g143_summon_rig_bridge_qa` 3, `g98_aha_hair_contact_pmx_tests` 7, `vrm_summon_rig_tests` 20
- `python3 scripts/check_wall.py`: PASS (`3719 file(s) scanned, 0 violations`)
