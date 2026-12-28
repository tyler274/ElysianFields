# Audio Director: Commercial UUID Fallback, Thunder Bounds & Spoiler Gate

Module: `crates/ef-audio-director/src/commercial_audio_and_spoiler_gate.rs`
Tests: `crates/ef-audio-director/tests/commercial_audio_and_spoiler_gate_tests.rs`

## Guarantees

- **Commercial Voice UUID Gate (`is_valid_uuid_8_4_4_4_12`, `enforce_commercial_voice_uuid`)**:
  Validates strict `8-4-4-4-12` hex UUID syntax and replaces any
  `non_commercial_only`, `WikiClonedVoice`, empty, or malformed identifier
  with canonical narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e` under
  `DistributionProfile::Commercial`.
- **Thunder Delay Monotonicity (`checked_thunder_delay_ms`)**:
  Reuses `thunder_delay_ms` (`343 m/s`, exact `343 m -> 1_000 ms`, clamped to
  `MAX_THUNDER_DISTANCE_M`).
- **Zero-Restart Spatial Hot-Swap (`hot_swap_spatial_mode`)**:
  Switches between `HeadphonesBinauralHrtf` and `StereoSpeakers` with
  `restarts_required == 0` and verified `parity_ok == true`.
- **Book 1-4B Audio Cue Spoiler Gate (`audio_cue_contains_spoiler`, `scrub_audio_cue_label`)**:
  Pure-ASCII `\u{...}` confusable normalizer blocking fullwidth, Cyrillic,
  Greek, math-alphanumeric, enclosed, small-caps, Roman numerals, symbol
  leetspeak, and bidi RLO reversal strictly before Book 5A (`book_index < 5`).
- **Formal Coverage (zero assumption escapes)**:
  - `prove_thunder_delay_monotonic_and_bounded`
  - `prove_hot_swap_zero_restarts_and_commercial_gate`
