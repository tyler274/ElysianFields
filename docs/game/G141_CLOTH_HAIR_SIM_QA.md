# G141 Cloth & Hair Simulation QA (`DAB-2958`)

Pure-offline QA verification for `crates/ef-cloth-hair-sim` alongside the
`compute_haptic_pulse` duration-ceiling fix in `crates/ef-tabletop-audio-haptics`.

## Changes & Coverage Added

- `crates/ef-tabletop-audio-haptics/src/haptics.rs`: clamped `duration_ms` to `MAX_HAPTIC_DURATION_MS` (`500 ms`), aligning raw `compute_haptic_pulse` output with `clamp_haptic_pulse_pure`. Updated `crates/ef-tabletop-audio-haptics/tests/g141_haptics_qa.rs` and `docs/game/G141_HAPTICS_VOICE_CAST_QA.md`.
- `crates/ef-cloth-hair-sim/tests/g141_cloth_hair_sim_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `hair_solver_120hz_substep_caps_damping_sanitization_and_determinism`: verifies `FIXED_DT == 1/120`, non-finite `damping`/`collision_margin` sanitization during 120 Hz Cosserat stepping, pinned root invariance, unit quaternion norms, bit-exact `strands` determinism, `MAX_SUBSTEPS + 1` rejection, and `NaN` `inv_mass` rejection.
  - `cloth_solver_substep_bounds_sanitization_and_determinism`: verifies non-finite `damping`/`collision_margin` sanitization, `total_vertices`/`total_constraints` accounting, pinned vertex invariance, bit-exact `panels` determinism, `MAX_SUBSTEPS + 1` rejection, and negative `inv_mass` rejection.
  - `garter_seam_denier_curve_and_triangle_area_stretch_invariants`: verifies zero-tension zero indent/bulge, saturated garter clamps (`GARTER_MAX_SKINDENT_UM`, `GARTER_MAX_EDGE_BULGE_UM`), monotonic `10..=120` denier opacity (`1_800..=9_800` bps) with grazing boost bounded by `10_000` bps, and deterministic `compute_triangle_area_stretch`.

## Real Non-Blocking Note

- `HairSolver::damping`/`collision_margin` and `ClothSolver::damping`/`collision_margin` are sanitized locally inside `step()` rather than mutated on the struct field; direct `PartialEq` comparison of solver structs retains raw `NaN` field values even though simulated `strands`/`panels` match bit-for-bit.

## Verified Offline Gates

- `cargo fmt -p ef-tabletop-audio-haptics -p ef-cloth-hair-sim -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-tabletop-audio-haptics -p ef-cloth-hair-sim --all-targets -- -D warnings`: PASS (0 warnings, 0.36s)
- `cargo test -j 2 --offline --locked -p ef-tabletop-audio-haptics -p ef-cloth-hair-sim --lib --tests`: PASS (`65/65`)
  - `ef-tabletop-audio-haptics`: `42/42` (`lib` 0, `bevy_plugin_tests` 0, `director_tests` 28, `g140_tabletop_audio_haptics_audit_tests` 1, `g140_tabletop_audio_haptics_qa_tests` 4, `g141_haptics_qa` 3, `haptic_pulse_and_sfx_polyphony_bounds_tests` 2, `weather_lapidary_spatial_cues_tests` 4)
  - `ef-cloth-hair-sim`: `23/23` (`lib` 0, `bevy_plugin_tests` 0, `g140_cloth_hair_sim_audit_tests` 2, `g140_cloth_hair_sim_qa_tests` 4, `g141_cloth_hair_sim_qa` 3, `hair_cloth_hosiery` 11, `hosiery_and_ipc_stability_bounds_tests` 3)
