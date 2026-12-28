# Audiobook Cast Export: Commercial Voice Gate & Cue Bounds

Module: `crates/ef-audiobook-cast-export/src/voice_profile_commercial_gate_and_cue_bounds.rs`
Tests: `crates/ef-audiobook-cast-export/tests/voice_profile_commercial_gate_and_cue_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guard module
reusing `licensing::{CANONICAL_NARRATOR_UUID, DistributionProfile}` (zero new
local hash helpers).

## Invariants

1. **Commercial Voice Licensing Gate**:
   - Preserves `CANONICAL_NARRATOR_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
   - `DistributionProfile::Commercial` fails closed on `non_commercial_only`
     cloned voices and malformed UUIDs, routing strictly to the fallback UUID.
2. **Audio Cue Duration, Offset & Gain Bounds**:
   - `clamp_cue_gain_bps_pure` bounds gain strictly into `0..=10_000` bps.
   - `clamp_audio_cue_window_pure` guarantees `offset_ms + duration_ms <= track_duration_ms`
     with zero overflow.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`AUDIO_CAST_BOUNDS_KANI_HARNESS_COUNT == 2`):

1. `verify_commercial_voice_gate_fails_closed`
2. `verify_audio_cue_window_and_gain_bounds`
