# Local LLM Character Banter Architecture

Offline-first local LLM character banter and dynamic audio direction layer inside
`crates/ef-voice-emote-director` (`src/local_llm_persona.rs`). Designed for
`#![forbid(unsafe_code)]`, `wasm32-unknown-unknown` compatibility under default
features, zero network I/O, and deterministic fail-closed fallback.

## 1. Architecture Overview

```text
Gameplay / Weather Trigger (BanterTriggerEvent)
  |
  v
BanterRequestContext (persona, chapter, distribution_profile, seed, max_latency_ms)
  |
  v
LocalLlmChatRequest::build_banter_request()   [OpenAI-compatible / llama.cpp JSON]
  |
  v
LocalLlmBackend::complete_chat()              [host adapter or OfflinePersonaFallbackBackend]
  |
  v
Latency Gate -> JSON Parse -> ASCII/Tag Validation -> Spoiler Firewall (chapter-indexed)
  |
  v
Audio Direction Clamp (-24..=0 dB duck, -5000..=5000 bps delta) + Commercial UUID Gate
  |
  v
BanterCueOutput  --->  DirectedAudioCue (OmniVoice / Qwen-TTS / HOYO-MiX router)
```

No sockets or HTTP clients are compiled into `ef-voice-emote-director`. Any
`endpoint_url` passed in `BanterRequestContext` is validated strictly as a
loopback placeholder (`127.0.0.1`, `localhost`, or `::1`).

## 2. Wire Schema (OpenAI-Compatible / llama.cpp)

- **Request**: `LocalLlmChatRequest` mirrors `/v1/chat/completions` with `model`,
  `messages`, `temperature`, `max_tokens`, `stream: false`, `seed`, `stop`, and
  `response_format: { "type": "json_object" }`.
- **Response**: `LocalLlmChatResponse` carries `id`, `object`, `model`, `choices`,
  optional `usage`, and `latency_ms` checked strictly against `max_latency_ms`.
- **Inner Cue Payload** (`ef.local_llm.banter_cue.v1`):
  - `dialogue_line` (printable ASCII, `<= 220` bytes)
  - `emotion_tag` (printable ASCII)
  - `omnivoice_tag` (validated bracketed tag, optional; defaults to persona signature)
  - `audio_duck_db` (integer dB, clamped `-24..=0`)
  - `music_intensity_delta` (signed basis points, clamped `-5_000..=5_000`)
  - `weather_thunder_reaction` (optional printable ASCII audio/animation cue)

## 3. Eight Canonical Voice-Card Personas

| Persona | `speaker_id` | Archetype | Base Duck (dB) | Music Delta (bps) | Commercial Safe |
| --- | --- | --- | ---: | ---: | :---: |
| Stelle | `stelle` | Deadpan Cosmic Raccoon | -6 | +400 | No |
| Kafka | `kafka` | Velvet Tactician | -9 | +750 | No |
| Firefly | `firefly` | Earnest Blaze | -7 | +1200 | No |
| March 7th | `march_7th` | Bright Spark | -5 | +650 | No |
| Dan Heng | `dan_heng` | Archival Sentinel | -8 | -350 | No |
| Herta | `herta` | Imperious Savant | -6 | +300 | No |
| Aventurine | `aventurine` | High-Stakes Gambler | -7 | +900 | No |
| Aha Frame Narrator | `aha_narrator` | Wry Cosmic Storyteller | -10 | +1100 | Yes |

Under `DistributionProfile::Commercial`, every non-narrator cue fails closed to
`aha_narrator` bound to `00613a3b-6460-4b4c-81df-13b06418310e`.

## 4. Trigger Families

1. **Commander Combat** (`BanterTriggerEvent::CommanderCombat`): scales ducking
   and intensity higher when `lethal == true`.
2. **Commander Tax** (`BanterTriggerEvent::CommanderTax`): escalates cue
   priority to `Dramatic` when `tax_paid >= 6`.
3. **Ante Wagers** (`BanterTriggerEvent::AnteWager`): differentiates locked vs.
   settled escrow deals and NPC enforcement.
4. **Rain and Thunder** (`BanterTriggerEvent::WeatherThunder`): emits explicit
   `weather_thunder_reaction` tags (`duck_for_thunder_roll`, `speak_above_rain`,
   `soft_rain_backdrop`, `clear_ambient`) so HOYO-MiX stems and ambient thunder
   stay synchronized with spoken dialogue.

## 5. Fail-Closed Spoiler Firewall

Every output field is scanned against chapter-indexed `SPOILER_GATE_RULES`
(including obfuscated separator-stripped matching for the restricted v4.x
frame-narrator true name prior to chapter `500` and arc-specific lore reveals):

- `SpoilerFilterMode::RejectAndFallback` (default): discards the offending
  model output and emits a clean deterministic offline line with
  `spoiler_redacted = true` and `used_offline_fallback = true`.
- `SpoilerFilterMode::RedactInPlace`: replaces offending spans with `[REDACTED]`
  and falls back to full redaction if obfuscated matches survive.

## 6. Formal Verification Harnesses

Four zero-assumption `#[cfg(kani)]` harnesses in `src/local_llm_persona.rs`
prove:

- `verify_audio_duck_and_intensity_clamps_bounded`
- `verify_latency_budget_fail_closed`
- `verify_commercial_gate_always_uses_narrator_fallback`
- `verify_intensity_apply_bounded_to_bps_scale`
