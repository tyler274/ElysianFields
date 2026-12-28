# G143 Audio Directors and Raytraced Audio QA

## Scope

Branch: `feat/g143-audio-directors-qa` (base `8bab0686`).
Crates verified: `ef-audio-director`, `ef-spatial-audio-director`, and `ef-raytraced-audio-bevy`.
No `Cargo.toml`, `Cargo.lock`, production, or rules files were modified.

## Deliverables

1. `crates/ef-audio-director/tests/g143_audio_directors_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - Thunder delay clamping (`343 m/s` default, `MAX_THUNDER_DISTANCE_M` ceiling, `u32::MAX` saturation, `300..=380 m/s` speed bounds, saturating `u64` trigger time).
   - Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` enforcement across malformed/empty UUIDs and `WikiClonedVoice` entries, plus Book 1-4B spoiler cue redaction and Book 5A unlock.
   - 7-stem adaptive crossfade matrix, weather stem gain/ducking bounds, zero-restart headphone/speaker hot-swap parity, and deterministic `step_audio_director_showcase()` verification.

2. `crates/ef-spatial-audio-director/tests/g143_spatial_directors_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `NaN` / `+Inf` / `-Inf` sanitization across `compute_stereo_gains`, `compute_vbap_51_gains`, `compute_itd_seconds`, `AttenuationModel::gain_for_distance`, `compute_air_absorption_gain`, and `peak_limit`.
   - Integer `343 m/s` thunder delay checks (`0`, `343`, `686`, `MAX_LIGHTNING_DISTANCE_M`, overflow refusal, `u64::MAX` saturation).
   - Deterministic `run_spatial_audio_director_showcase()` report parity verifying zero clipping, zero non-finite samples, and Commercial narrator fallback enforcement.

3. `crates/ef-raytraced-audio-bevy/tests/g143_raytraced_audio_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `PendingThunderQueue` `343.0 m/s` arrival timing, non-finite / negative / zero `dt` safety, and `MAX_PENDING_THUNDER_ENTRIES` cap enforcement.
   - Indoor/outdoor weather rain-muffling coupling (`outdoor_factor = 0.9` vs `0.0`), non-finite weather parameter sanitization, and `apply_weather_coupling_to_params` NaN cutoff guard.
   - Ray-bounce depth and absorption basis-point bounds, monotonic multi-bounce attenuation, and `raytracer_dir_to_binaural_dir` `+Z -> -Z` polarity flip and NaN fallback.

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-audio-director -p ef-spatial-audio-director -p ef-raytraced-audio-bevy -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-audio-director -p ef-spatial-audio-director -p ef-raytraced-audio-bevy --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-audio-director -p ef-spatial-audio-director -p ef-raytraced-audio-bevy --lib --tests`: PASS (`103/103`)
  - `ef-audio-director`: `43/43` (`lib` 0, `adaptive_soundscape_and_thunder_cues_tests` 3, `audio_director_tests` 20, `bevy_plugin_tests` 0, `commercial_audio_and_spoiler_gate_tests` 3, `g140_audio_director_audit_tests` 4, `g140_audio_director_qa_tests` 4, `g141_audio_director_qa` 2, `g143_audio_directors_qa` 3, `weather_stem_and_hrtf_tests` 4)
  - `ef-raytraced-audio-bevy`: `21/21` (`lib` 0, `g140_raytraced_audio_bevy_audit_tests` 3, `g140_raytraced_audio_bevy_qa_tests` 3, `g141_rt_audio_bevy_qa` 4, `g143_raytraced_audio_qa` 3, `ray_bounce_and_absorption_bounds_tests` 2, `raytraced_audio_bevy_tests` 6)
  - `ef-spatial-audio-director`: `39/39` (`lib` 0, `bevy_plugin_tests` 0, `emitter_and_thunder_delay_bounds_tests` 2, `g140_raytraced_audio_thunder_qa_tests` 3, `g140_spatial_audio_director_audit_tests` 2, `g141_spatial_audio_qa` 4, `g142_spatial_director_qa` 5, `g143_spatial_directors_qa` 3, `spatial_audio_tests` 20)
- `python3 scripts/check_wall.py`: PASS (`3756 file(s) scanned, 0 violations`)
