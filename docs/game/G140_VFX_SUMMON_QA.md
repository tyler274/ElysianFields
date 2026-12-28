# G140.188 QA: `ef-vfx-summon`

Clean-room integration QA suite verifying summon VFX timeline monotonicity,
invalid-duration and instant-skip safety, particle budget clamping and
conservation, shader/palette safety, and deterministic JSON round-trips.

Note: `ef-vfx-summon` does not expose a standalone hash digest; determinism is
verified via identical `CameraRailPose` / `ParticleBudgetPool` outcomes and
byte-identical pure-ASCII `serde_json` serialization.

## Test File

- `crates/ef-vfx-summon/tests/g140_vfx_summon_qa_tests.rs`

## Coverage

1. `summon_timeline_monotonicity_invalid_duration_and_skip_safety`: verifies
   non-positive/non-finite durations fall back safely to `1.0s`, phase and
   `hologram_progress` advance monotonically across `0..=100` samples with
   finite camera transforms, negative/NaN/Inf `dt` values are ignored, and
   clamping `dt >= duration` safely reaches `SummonPhase::Completed` at
   `hologram_progress == 1.0`.
2. `particle_budget_clamping_conservation_and_phase_weights`: verifies
   `allocate_particles_pure` and `retire_particles_pure` conservation across
   extreme `u32::MAX` and `0` boundaries, bounded `summon_phase_particle_weight_bps`,
   custom-cap clamping, pure-ASCII `ParticleBudgetError` strings, embedded
   WGSL catalog validation, and HDR safety across all 10 Paths and 7 Elements.
3. `deterministic_sequence_audio_and_json_roundtrip`: verifies deterministic
   pure-ASCII JSON round-trips for `SummonSequence`, `ParticleBudgetPool`, and
   `AudioCrossfadeCommand`, plus `BossPhaseAudioDirector::trigger_betrayal_stinger`
   silent fallback and active-track preservation.
