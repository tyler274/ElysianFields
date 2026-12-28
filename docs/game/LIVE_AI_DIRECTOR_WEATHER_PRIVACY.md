# Live HSR AI Director: Weather Reactions and Privacy Scoring

Pure-integer, zero-float, `wasm32`-clean live director module in
`crates/ef-live-ai-director/src/weather_reactions_and_privacy.rs`.

## Overview

1. **Thunder Propagation Sync (`director_thunder_propagation_ms`, `director_thunder_reaction_timestamp_ms`)**
   - Integer speed-of-sound delay (`343 m/s`, clamped `<= 20_000 m`) plus bounded reaction lag (`<= 1_500 ms`).
2. **Privacy-Safe Public-Zone Threat Scoring (`score_public_threat_bps`)**
   - Strictly zeros `hidden_hand_threat_bps` and `private_decklist_threat_bps` whenever
     `decklists_visible == false`; total clamped to `0..=10_000` BPS.
3. **Book 1-4B Spoiler Firewall Guard (`director_line_has_spoiler`, `scrub_director_line_ascii`)**
   - Blocks plain, Cyrillic, Greek, fullwidth, math alphanumeric, bidi-reversed, zero-width,
     and leetspeak variants prior to Book 5A (`book_index < 5`) while normalizing output to pure ASCII.
4. **Commercial Fallback Routing (`DIRECTOR_COMMERCIAL_FALLBACK_UUID`)**
   - Routes cloned lines under `DirectorDistributionMode::Commercial` to
     `00613a3b-6460-4b4c-81df-13b06418310e`.
5. **Deterministic Digest (`DirectorReactionCue`)**
   - Reuses existing `crate::search::fnv1a_64` (zero new `fnv1a_*` helpers).

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_hidden_threat_zero_effect_when_decklists_hidden`: proves hidden threat inputs
  have zero effect when `decklists_visible == false`.
- `verify_thunder_reaction_ts_ge_propagation`: proves thunder reaction timestamps always
  meet or exceed `flash_ts_ms + propagation_ms`.
