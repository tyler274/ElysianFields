# Weather Banter Cues, Thunder Sync, and Commercial Voice Fallback

Pure-integer, zero-network, `wasm32`-clean cue scheduling module in
`crates/ef-voice-emote-director/src/weather_and_commercial_cues.rs`.

## Overview

1. **Thunder Propagation Sync (`thunder_propagation_delay_ms`, `thunder_reaction_delay_ms`)**
   - Uses integer speed-of-sound math (`343 m/s`) clamped to `MAX_THUNDER_DISTANCE_M = 20_000`.
   - Adds a bounded character reaction lag (`MAX_REACTION_LAG_MS = 1_500`) after sound arrival.

2. **Lapidary Intaglio Reveal Fanfare Callouts (`schedule_lapidary_fanfare_cue`)**
   - Maps `GemIntaglioTier` (`None`, `FrontSignetIntaglio`, `ReverseCharacterIntaglio`,
     `EssexCrystalMasterwork`) to deterministic cue priority and stagger delay.

3. **Commercial Voice Licensing Fallback (`resolve_commercial_voice_route`)**
   - Under `DistributionProfile::Commercial`, any cloned or non-commercial-safe voice
     fails closed to `AHA_NARRATOR_SPEAKER_ID` and the cleared narrator UUID
     `00613a3b-6460-4b4c-81df-13b06418310e`.

4. **Book 5A Pure-ASCII Spoiler Firewall (`scrub_spoiler_pure_ascii`)**
   - Filters non-printable/non-ASCII characters to spaces and redacts the gated v4.x
     frame-narrator alias (constructed via `concat!`) prior to chapter `500`.

5. **Deterministic FNV-1a Digest (`WeatherCommercialCueBundle`)**
   - Reuses `ef_core::digest` through `crate::types::{FNV1A_OFFSET_BASIS, fnv1a_*}`.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_commercial_profile_blocks_non_commercial_voices`: proves `Commercial`
  never emits `non_commercial_only` voices and always routes restricted voices to
  the cleared narrator fallback UUID.
- `verify_thunder_reaction_delay_ge_propagation`: proves scheduled reaction delay
  is always greater than or equal to the speed-of-sound propagation delay.
