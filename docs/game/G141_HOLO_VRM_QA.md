# G141 Holo Summon & VRM Rig Bridge QA (`DAB-2942`)

Pure-offline QA verification for `crates/ef-holo-summon-director` and
`crates/ef-vrm-summon-rig-bridge` (test + doc only; zero runtime or `Cargo.*`
edits).

## Test Coverage Added

- `crates/ef-holo-summon-director/tests/g141_holo_summon_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `summon_sequence_bounds_and_boss_phase2_payload_fail_closed`: empty/whitespace `summon_id` and `actor_id`, missing `BossPhase2` payload, `trigger_hp_pct` (`0`, `100`), empty `stinger_id`, non-finite/out-of-range `rematerialize_scale`, hitstop budget overrun, `validate_beat_cue_sequence` budget ceiling and overrun, `InstantTacticalSkip` non-zero `blocking_duration_ms`, out-of-order keyframes, and timestamp past end.
  - `non_finite_track_and_camera_parameters_rejected_cleanly`: `CameraRailSpline::sample` on `NaN`/`Inf`/`-Inf`, `CameraSafeZone::check_pose` on non-finite coordinates/FOV and exclusion-volume clipping, and `validate_holo_summon` rejecting non-finite `VfxShader.intensity`, `CameraBeat.shake_intensity`, `AudioSfx.duck_music_db`, `StageRigCue.scale`, and `HitstopPulse.intensity`.
  - `mid_playback_instant_skip_matches_full_playback_and_digests_are_deterministic`: mid-playback `trigger_instant_skip()` for `BossPhase2` and `AeonEpiphany` (`blocking_after_skip_ms == 0`, `hitstop_remaining_ms() == 0`, bit-exact `final_board` parity with full playback, empty follow-up steps), tampered `digest` and `final_board_digest` detection, and `-0.0`/`+0.0` canonicalization in `BoardSnapshot::digest()`.
- `crates/ef-vrm-summon-rig-bridge/tests/g141_vrm_rig_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `spawn_transform_and_spring_chain_non_finite_sanitization`: `compute_spawn_transform` rejects non-finite position/yaw/scale and clamps out-of-bounds XYZ and yaw into `(-PI, PI]`; `SpringBoneChain::default_chain` sanitizes non-finite/non-positive segment length and caps node count; `validate_spring_bone_chain` rejects negative `hit_radius` and non-finite `local_offset`; `validate_binding` rejects non-finite `spawn_transform.world_position`.
  - `material_table_ray_rule_and_aniso_roughness_gates`: `clamp_anisotropic_roughness` fallback (`0.35` on non-finite) and `[0.04, 0.96]` clamp; `default_summon_material_table` coverage of all 7 `HosieryPreset` and 4 `FoilFinish` entries; `RayRule` enforcement (`Transmissive` for `SolidWeave`, `AlphaMasked` for open-lattice presets, `max_bounces` bounds); finite `evaluate_hosiery_material` outputs under non-finite `area_stretch`.
  - `choreography_plan_tamper_detection_and_deterministic_digests`: empty `actor_id` rejection, deterministic `step_summon_choreography` across `ChoreographyKind::ALL` under `InstantTacticalSkip` (`0 ms`), tampered `digest`, truncated beats, beat overrun past `total_duration_ms`, and tampered `blocking_duration_ms` on skip mode.

## Real Non-Blocking Gaps Observed

1. **Asset Licensing Gates Delegated Upstream**: Neither `ef-holo-summon-director` nor `ef-vrm-summon-rig-bridge` contains `Commercial` / `NonCommercial` (`DistributionProfile`) or voice-fallback UUID fields. Licensing enforcement lives upstream in the voice/asset registry crates.
2. **`validate_binding` Bounds Check Scope**: `crates/ef-vrm-summon-rig-bridge/src/rig.rs` verifies `spawn_transform` finiteness and `clamped_scale` range, but does not re-check `world_position` against tabletop extents (`TABLETOP_HALF_EXTENT_X`, `TABLETOP_MIN_Y..=TABLETOP_MAX_Y`, `TABLETOP_HALF_EXTENT_Z`) or `yaw_rad` inside `(-PI, PI]` if a `VrmSummonBinding` is constructed or deserialized bypassing `compute_spawn_transform`.
3. **DRY Note (Local FNV-1a Helper)**: `crates/ef-vrm-summon-rig-bridge/src/timeline.rs` maintains local `hash_bytes`/`hash_u64` FNV-1a helpers instead of sharing a common workspace helper.

## Verified Offline Gates

- `cargo fmt -p ef-holo-summon-director -p ef-vrm-summon-rig-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-holo-summon-director -p ef-vrm-summon-rig-bridge --all-targets -- -D warnings`: PASS (0 warnings, 6.67s)
- `cargo test -j 2 --offline --locked -p ef-holo-summon-director -p ef-vrm-summon-rig-bridge --lib --tests`: PASS (`75/75`)
  - `ef-holo-summon-director`: `32/32` (`lib` 0, `bevy_plugin_tests` 0, `g140_holo_summon_director_audit_tests` 3, `g140_holo_summon_director_qa_tests` 3, `g141_holo_summon_qa` 3, `holo_summon_tests` 21, `summon_choreography_and_camera_bounds_tests` 2)
  - `ef-vrm-summon-rig-bridge`: `43/43` (`lib` 0, `any_hair_bridge_tests` 5, `bevy_plugin_tests` 0, `bone_index_and_spring_chain_bounds_tests` 3, `g140_vrm_summon_rig_bridge_audit_tests` 2, `g140_vrm_summon_rig_bridge_qa_tests` 3, `g141_vrm_rig_qa` 3, `g98_aha_hair_contact_pmx_tests` 7, `vrm_summon_rig_tests` 20)
