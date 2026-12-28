# G145 Ray-Traced Audio and Weather Acoustics E2E QA

Scope: `bevy-raytraced-audio`, `ef-raytraced-audio-bevy`,
`bevy-weather-core`, and `ef-spatial-audio-director`.

## Findings and Targeted Fixes

1. **`crates/ef-raytraced-audio-bevy/src/thunder.rs`**
   - **`schedule_thunder_from_bolt_oriented`**: computed Euclidean bolt-to-listener
     distance in `f64` so extreme finite strike coordinates (e.g. `1.0e20 m`)
     saturate cleanly to the `50_000.0 m` horizon (`145.77 s`) instead of
     overflowing `f32` squared distance to `+Inf` and collapsing to `0.0 m`.
   - **`PendingThunderQueue::tick`**: fixed the non-finite `raw_elapsed`
     fallback, which previously divided `entry.total_delay_s` (already in
     seconds) by `SPEED_OF_SOUND_MPS` a second time; it now clamps
     `entry.total_delay_s` directly (or `0.0` if non-finite).

2. **Verified audit-clean crates**
   - `bevy-raytraced-audio`: pure-integer ITD (`0..=700 us`), ILD, bounce caps
     (`0..=16`), and strict acoustic energy conservation.
   - `bevy-weather-core`: `f64` thunder distance saturation, non-finite
     sanitization, and `ReducedMotion` lightning flash level/delta caps.
   - `ef-spatial-audio-director`: odd-symmetric Woodworth ITD, equal-power
     stereo panning, clamped attenuation, soft-knee peak limiting, and
     overflow-safe integer thunder-delay bounds.

## Added QA Suites

- `crates/bevy-raytraced-audio/tests/g145_audio_weather_acoustics_qa.rs`
- `crates/bevy-weather-core/tests/g145_audio_weather_acoustics_qa.rs`
- `crates/ef-raytraced-audio-bevy/tests/g145_audio_weather_acoustics_qa.rs`
- `crates/ef-spatial-audio-director/tests/g145_audio_weather_acoustics_qa.rs`

## Verification

Offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):

- `cargo fmt -p bevy-raytraced-audio -p bevy-weather-core -p ef-raytraced-audio-bevy -p ef-spatial-audio-director -- --check`: PASS
- `cargo clippy --offline --locked -j 2 -p bevy-raytraced-audio -p bevy-weather-core -p ef-raytraced-audio-bevy -p ef-spatial-audio-director --all-targets -- -D warnings`: PASS (0 warnings, `1.26s`)
- `cargo test --offline --locked -j 2 -p bevy-raytraced-audio -p bevy-weather-core -p ef-raytraced-audio-bevy -p ef-spatial-audio-director --lib --tests`: PASS (`134/134`)
  - `bevy-raytraced-audio`: `32/32`
  - `bevy-weather-core`: `35/35`
  - `ef-raytraced-audio-bevy`: `25/25`
  - `ef-spatial-audio-director`: `42/42`
- `python3 scripts/check_wall.py`: PASS (`4129 file(s) scanned, 0 violations`)
- Clean-room and pure-ASCII scan: PASS (`6 files, 0 violations`)
