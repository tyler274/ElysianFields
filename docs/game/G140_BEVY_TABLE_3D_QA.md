# G140 Bevy 3D Table Staging, Camera Rigs, and Lighting Preset QA

Integration QA suite added at
`crates/ef-bevy-table-3d/tests/g140_bevy_table_3d_qa_tests.rs` exercising
`ef-bevy-table-3d` default-feature public APIs (full PBR scene lighting types
such as `Table3dSceneConfig`, `DirectionalLight`, `PointLight`, and
`GlobalAmbientLight` live behind the opt-in `3d-pbr` feature, while staging
bounds, camera rigs, emissive clamping presets, clarity transitions, and the
headless ECS runtime compile unconditionally and on `wasm32`).

## Verified Invariants

1. **Staging Slot-Grid & Orbit Bounds**:
   - Validates `validate_slot_grid_coord_pure` fail-closed errors
     (`EmptyGrid`, `GridDimensionExceeded`, `SlotOutOfBounds`),
     `clamp_slot_grid_coord_pure`, `clamp_orbit_pitch_ddeg_pure`
     (`-850..=850` ddeg), `wrap_orbit_yaw_ddeg_pure` (`0..3_600` ddeg),
     `clamp_card_elevation_mm_pure` (`0..=2_000` mm), and
     `TableOrbitPoseBounded::from_raw_clamped`.
2. **Camera Rig Presets, Damping & Seat Anchors**:
   - Confirms `compute_camera_pose` and `CommanderCameraRig::retarget` produce
     finite, above-plane camera poses across `Duel1v1Vertical` and
     `CommanderAdaptiveSeats` and all five `CameraFocusTarget` variants, with
     four separated Commander seat anchors and bounded `ease_out_cubic` /
     `lerp_3d` helpers.
3. **Emissive Lighting Clamping, Clarity & Headless Runtime**:
   - Checks `StellaronGemVariant::ALL` pure-ASCII keys, bounded PBR constants,
     HDR/LDR bounds via `clamp_emissive_preserving_hue`,
     `ClarityTransitionState` transitions, `VfxTriggerQueue` bounded FIFO
     retention, and clean `build_headless_tabletop_3d_app()` updates.
