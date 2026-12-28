# Audio Director: Weather Stem Crossfade, Thunder Ducking & HRTF Switch

Module: `crates/ef-audio-director/src/weather_stem_and_hrtf.rs`
Tests: `crates/ef-audio-director/tests/weather_stem_and_hrtf_tests.rs`

## Capabilities

- **Weather Stem Crossfade (`WeatherStemMixBps`, `crossfade_weather_mix`)**:
  Pure-integer monotonic crossfade for `Rain`, `Wind`, `Fog`, and `Thunder`,
  strictly clamped to `0..=10_000` bps (`MAX_GAIN_BPS`) with zero overflow.
- **Thunder Delay & Ducking (`thunder_delay_ms`, `compute_thunder_duck_bps`, `apply_ducking_bps`)**:
  Models `343 m/s` acoustic arrival delay (clamped to `20_000 m`), applies an
  attack/hold/release ducking envelope capped at `8_500` bps, and attenuates
  music and ambience without clipping or underflow.
- **Spatial Output Switch (`SpatialOutputMode`, `resolve_spatial_output_mode`)**:
  Deterministic toggle between `HeadphonesBinauralHrtf` (HRTF enabled,
  crossfeed `1_500` bps, width `10_000` bps) and `StereoSpeakers` (HRTF off,
  crossfeed `0` bps, width `8_500` bps).
- **Commercial Fallback Gate (`route_weather_stem_for_profile`)**:
  Under `DistributionProfile::Commercial`, every `non_commercial_only` stem or
  `VoiceSourceKind::WikiClonedVoice` redirects fail-closed to canonical narrator
  UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
- **Formal Coverage (zero assumption escapes)**:
  - `prove_stem_crossfade_gains_bounded_no_overflow`
  - `prove_commercial_fallback_never_selects_non_commercial_stem`
