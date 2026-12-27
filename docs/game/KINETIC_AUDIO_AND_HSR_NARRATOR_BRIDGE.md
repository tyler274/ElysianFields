# Kinetic UI Stereo SFX Coupling and HSR Narrator Event Bridge

Pure-ASCII offline architecture specification for deterministic kinetic UI stereo
SFX synthesis in `ef-audio-playback-bridge` and tabletop event narration plus
the offline local-LLM JSON contract in `ef-voice-emote-director`.

## 1. Non-Negotiable Invariants

- `#![forbid(unsafe_code)]`, `wasm32`-clean `--lib`, and pure ASCII strings.
- Zero live network calls: local-LLM support is strictly an offline prompt builder,
  JSON parser, validator, and fail-closed fallback router.
- Commercial fallback invariant: every `Commercial` narration cue resolves to
  `aha_narrator` bound to `00613a3b-6460-4b4c-81df-13b06418310e`.
- Spoiler firewall: restricted early-volume frame-narrator names are scrubbed
  fail-closed in event fields, generated cues, prompts, and local-LLM responses.
- Zero external dependency churn: `ef-audio-playback-bridge` mirrors the
  `bevy-kinetic-ui` `UiSfxEvent` vocabulary without pulling Bevy into default builds.

## 2. Kinetic UI Stereo SFX Coupling (`ef-audio-playback-bridge::kinetic_sfx`)

Mirrors `bevy-kinetic-ui::UiSfxKind` with five discrete cue families:

| Kind | Synth Mode | Base Gain (dB) | Standard Duration (ms) | Reduced-Motion Duration (ms) |
| --- | --- | ---: | ---: | ---: |
| `HoverTick` | `SineTick` | `-10.0` | `45` | `65` |
| `TabWhip` | `SweptWhoosh` | `-6.0` | `160` | `220` |
| `ConfirmSlash` | `SlashAccent` | `-4.5` | `140` | `190` |
| `BackCancel` | `DescendingSweep` | `-7.5` | `130` | `180` |
| `FlashInvert` | `TransientFlash` | `-3.5` | `75` | `120` |

### Constant-Power Stereo Panning Law

Inputs are sanitized (`NaN`/`Inf` -> `0.0`) and clamped strictly to `[-1.0, 1.0]`
(`pan`) and `[0.0, 1.0]` (`intensity`). Stereo channel gains are computed via:

```text
norm  = (pan + 1.0) * 0.5
angle = norm * (PI / 2)
left  = cos(angle)
right = sin(angle)
```

This guarantees `left^2 + right^2 == 1.0` across the entire clamped domain
(`(1.0, 0.0)` hard left, `(sqrt(0.5), sqrt(0.5))` center, `(0.0, 1.0)` hard right).

### `REDUCED_MOTION` Soft Attenuation

When `reduced_motion` is `true`:

- General cues attenuate by `REDUCED_MOTION_SFX_ATTENUATION_DB` (`-6.0 dB`).
- `FlashInvert` attenuates by `REDUCED_MOTION_FLASH_ATTENUATION_DB` (`-12.0 dB`).
- Frequency sweep range and pitch deviation scale by `REDUCED_MOTION_SFX_SPEED_SCALE`
  (`0.35`).
- Envelope attack times lengthen and deterministic noise mix drops to `35%`.

### Deterministic PCM / WAV Trigger Synthesis

`KineticSfxCue::from_event(...)` attaches a `KineticSfxPcmTrigger` descriptor
(waveform mode, sample rate, frame count, start/end frequency, attack/decay ms,
noise mix, and FNV-1a noise seed). `synthesize_kinetic_sfx_pcm(&cue)` renders
repeatable 24 kHz 16-bit stereo PCM, applies `soft_knee_limit`, encodes a
verified 44-byte RIFF/WAVE header, and returns RMS/peak metrics plus the FNV-1a
checksum (`clipped_samples == 0`, `nan_or_inf_samples == 0`).

## 3. HSR Character and Aeon Aha Event Cues (`ef-voice-emote-director::narrator_events`)

`TableEventCueInput` covers four high-signal tabletop event families:

1. `DecklistVisibilityReveal`:
   - `Closed`: dramatic hidden-tech surprise line.
   - `Open`: standard analytical open-ledger line.
2. `RaccoonBetrayalDrop`:
   - Critical betrayal line reporting stolen unsecured items, scrap value, and
     whether soulbound starter cards remained protected.
3. `AnteWagerLocked` and `AnteSettled`:
   - Supports `PlayerNegotiated`, `NpcEnforced` (with clamped broker fee BPS),
     and `EnvironmentalEnforced` (hazard toll with no player beneficiary).
4. `GemCutCompleted`:
   - Mirrors `Raw..=Flawless` ascendancy grades and `None`, `FrontSignetIntaglio`,
     `ReverseCharacterIntaglio`, and `EssexCrystalMasterwork` tiers.
   - `derive_intaglio_tier(...)` enforces peak optics for `EssexCrystalMasterwork`
     (`iso >= 9000`, `cos >= 9000`, `fire >= 8500`, `windowing_penalty <= 500`,
     plus master schematic ownership).

`route_table_event_cue(event, profile, preferred_speaker, seed)` returns a
pure-ASCII `DirectedAudioCue`:

- Under `DistributionProfile::Commercial`, every cue resolves to `aha_narrator`
  with `voice_id` and `fallback_voice_id` locked to
  `00613a3b-6460-4b4c-81df-13b06418310e` and `non_commercial_only == false`.
- Under `DistributionProfile::NonCommercial`, a valid spoiler-safe character
  speaker may emit a cloned voice reference while still preserving the locked
  `fallback_voice_id`.

## 4. Offline Local-LLM JSON Contract

All local-LLM helpers operate strictly offline with zero HTTP or socket code:

- Schema tag: `LOCAL_LLM_CUE_SCHEMA_VERSION` (`"hsr_narrator_cue_v1"`).
- `build_local_llm_cue_prompt(event, profile, preferred_speaker)` emits a
  `LocalLlmCuePrompt` containing sanitized event metadata, ASCII/firewall flags,
  and the locked commercial fallback UUID.
- `try_parse_local_llm_response(raw_json)` validates JSON structure, schema
  version, printable ASCII, length (`<= 240`), bracketed OmniVoice tag syntax,
  and spoiler firewall compliance.
- `resolve_local_llm_cue_or_fallback(...)` returns a `LocalLlmCueResolution`
  that fails closed to `route_table_event_cue(...)` on any error and records
  `used_offline_fallback` plus `rejection_reason`.
