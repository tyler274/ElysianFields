# G140.195 QA: `ef-scene-studio`

Clean-room integration QA suite verifying scene timeline, camera FOV, and
preset-slot bounds, scene document and history invariants, typed script graph
validation/evaluation, and deterministic document digests.

Note: spoiler-firewall scrubbing lives in sibling story/voice crates rather
than `ef-scene-studio`.

## Test File

- `crates/ef-scene-studio/tests/g140_scene_studio_qa_tests.rs`

## Coverage

1. `timeline_camera_fov_and_preset_slot_exact_boundaries`: verifies exact
   inclusive/exclusive boundaries and clamping for `timeline_ms`
   (`0..=MAX_TIMELINE_MS`), camera FOV decidegrees (`200..=950`), and
   preset-slot indices (`0..preset_count <= MAX_PRESETS`), plus pure-ASCII
   `StudioBoundError` JSON round-trips.
2. `scene_doc_validation_transform_parent_cycles_and_history_undo`: verifies
   `Transform3D::validate` rejects non-finite values, non-positive scales, and
   non-unit quaternions; `validate_scene_doc` detects empty IDs, dangling
   parents, and multi-node cycles; and `SceneHistoryStack` enforces empty-stack
   errors, parent-cycle/child-removal guards, zero-depth history no-ops, and
   exact digest restoration across `undo`/`redo`.
3. `script_graph_validation_eval_determinism_and_scene_digest`: verifies
   `validate_script_graph` detects port-type mismatches and cycles,
   `evaluate_script_event` produces deterministic action lists and enforces
   `max_steps`, and `compute_scene_digest` is deterministic, mutation-sensitive,
   and preserved across pure-ASCII `EfSceneDoc` JSON round-trips.
