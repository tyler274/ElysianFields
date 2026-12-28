# G140 Audio Playback Bridge QA

Integration test suite in
`crates/ef-audio-playback-bridge/tests/g140_audio_playback_bridge_qa_tests.rs`
covering HOYO-MiX stem ducking, spatial mix bounds, commercial voice licensing
gates, canonical narrator fallback, and bounded playback channel accounting.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `stem_ducking_spatial_pan_and_crossfade_mix_bounds` | `AudioBusKind`, `apply_ducking_and_mute_pure`, `constant_power_pan_gains`, `equal_power_crossfade_gains`, sanitizers, `soft_knee_limit` | Mute always yields `0`; only `Music`/`Ambience` duck; floor never amplifies quiet buses; unity-power stereo pan and crossfade; non-finite input safety; limiter bounds `[-1.0, 1.0]` |
| `commercial_voice_gate_substitutes_cloned_voices_with_canonical_narrator_fallback` | `enforce_voice_gate` | `NonCommercial` retains cloned ID; `Commercial` substitutes `00613a3b-6460-4b4c-81df-13b06418310e`, sets `fallback_applied`, and strips offline cloned asset path |
| `commercial_voice_gate_fails_closed_when_cloned_voice_lacks_prompt_or_fallback` | `enforce_voice_gate` fail-closed paths | Blank `design_prompt`, non-canonical fallback UUID, or `voice_type == "cloned"` without fallback return `CommercialGateBlocked` |
| `narrator_cue_hook_and_playback_pool_enforce_commercial_fallback_and_caps` | `resolve_aha_narrator_cue`, `PlaybackBusPoolState` | All 6 planetary suites substitute unauthorized voice IDs with canonical narrator UUID and spoiler-safe ASCII labels; channel pool conserves `active + released == acquired` and respects `MAX_PLAYBACK_CHANNELS` |
