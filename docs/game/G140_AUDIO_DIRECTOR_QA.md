# G140 Audio Director QA

Integration QA suite `crates/ef-audio-director/tests/g140_audio_director_qa_tests.rs`
validates four contracts strictly through the public API of `ef-audio-director`
(`#![forbid(unsafe_code)]`, pure ASCII, zero live hardware initialization):

1. **Scene-state mood routing and 7-stem crossfade convergence**:
   Checks all `WorldAlbum` and `MusicState` combinations, mandatory boss phase-two
   stingers, `HoldLoop` re-entry, typed errors on unknown albums / zero BPM / zero meter,
   and monotonic basis-point convergence across all six `SoundscapeGameState` profiles.
2. **Ducking envelopes and crossfade bounds**:
   Checks invalid ducking rules and non-finite gain rejection, zero-duration cue ignore,
   non-double-ducking under overlapping `Voice` and `SfxMythic` triggers with full recovery,
   `343 m/s` thunder delay and ceiling clamping, speed-of-sound bounds, and clipping safety.
3. **Commercial narrator fallback UUID gate and spoiler scrubbing**:
   Verifies `CANONICAL_NARRATOR_FALLBACK_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`),
   fail-closed blocking of unbacked or mismatched-UUID wiki clones under `Commercial`,
   substitution routing for backed clones and weather stems, zero-restart headphone/speaker
   hot-swap parity, and Book 1-4B spoiler cue redaction.
4. **Deterministic showcase and weather snapshot digests**:
   Verifies repeat equality and serde JSON round-tripping of `step_audio_director_showcase()`
   and 16-hex-char digest determinism and mode sensitivity of `step_weather_audio_snapshot()`.
