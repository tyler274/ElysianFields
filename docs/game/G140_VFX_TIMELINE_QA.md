# G140 VFX Timeline QA

Integration QA report for `crates/ef-vfx-timeline`, implemented in
`crates/ef-vfx-timeline/tests/g140_vfx_timeline_qa_tests.rs`.

## Scope

1. **Keyframe monotonicity and duration bounds**:
   - Compiles all 15 `(ChoreographyKind, AnimationPaceMode)` timelines and
     verifies `validate_choreography`, `validate_compiled_choreography_timestamps`,
     finite track parameters in canonical bounds, pure-ASCII labels, and
     `total_duration_ms <= MAX_VFX_DURATION_MS`.
   - Verifies fail-closed `DurationTooLong`, `OutOfOrderKeyframe`, and
     `KeyframePastDuration` errors.
2. **Duration clamping, active-effect cap, and intensity basis points**:
   - Confirms `FastTurbo` scales strictly below `Cinematic` with `>= 1 ms` floor
     for non-zero durations while preserving keyframe count.
   - Verifies `clamp_active_vfx_cap_pure`, `clamp_intensity_bps_pure`, and exact
     slot conservation across `acquire_vfx_slots_bounded_pure` and
     `release_vfx_slots_bounded_pure`.
3. **Instant 0 ms skip accessibility and flush parity**:
   - Verifies every `ChoreographyKind` under `InstantTacticalSkip` has `0 ms`
     total and blocking duration, all keyframes at `time_ms == 0`, finishes in
     one `step_ms(0)` with `progress() == 1.0`, and preserves compact skip SFX,
     `SummonPhase::Completed`, and final rig clip state.
   - Verifies `flush_remaining()` emits strictly unplayed keyframes once.
4. **Deterministic timeline digest and tamper rejection**:
   - Confirms identical `digest` and JSON round-trip equality across repeated
     compiles and showcase reports, plus sensitivity to `object_id` and mode.
   - Verifies fail-closed rejection on tampered digests, past-end timestamps,
     blocking skip durations, and non-finite `duck_music_db`.
