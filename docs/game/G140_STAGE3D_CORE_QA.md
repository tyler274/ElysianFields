# G140 Stage3D Core QA

Integration QA report for `crates/ef-stage3d-core`, implemented in
`crates/ef-stage3d-core/tests/g140_stage3d_core_qa_tests.rs`.

## Scope

1. **Act schema, path safety, voice licensing, and beat bounds**:
   - Validates clean `Stage3dAct` documents and fail-closed rejection on bad
     schema versions, duplicate cast/scene IDs, unknown references, non-finite
     or out-of-range `stereo_pan`, invalid `intensity`, out-of-range
     `blendshape_hint`, unsafe asset paths, and `non_commercial_only` voices
     under `DistributionProfile::Commercial`.
2. **Spoiler firewall across early vs unlocked volumes**:
   - Verifies early volumes (`book-01`..`book-04b`, `n1-*`, `n4-*`, `nc*`)
     block gated late-arc terms across titles, scene titles, dialogue text, and
     performance text fields (without embedding literal gated tokens in test
     source), while `book-05a` and `book-05b` unlock cleanly.
3. **Cue timeline monotonicity, stem gain clamping, and polyphony bounds**:
   - Checks `StageCueWindow::duration_ms`, `validate_cue_window_pure`,
     `validate_cue_pair_monotonic_pure`, `validate_cue_timeline_slice`,
     `clamp_stem_gain_bps_pure`, `clamp_active_stem_cap_pure`, and
     `StemPolyphonyState` saturation/underflow errors.
4. **Deterministic VRM expression pose mapping and JSON round-trip**:
   - Confirms JSON round-trip preserves `Stage3dAct` validity and verifies
     `map_beat_to_vrm_pose` emits deterministic, finite, normalized expression
     weights (`0.0..=1.0`) and head posture angles (`abs <= 15.0 deg`) across
     all 7 moods and intensities `0..=2`.
