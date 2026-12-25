# Audio, Voice & 3D VFX Choreography Specification

Authoritative cross-crate contract uniting adaptive music direction (`ef-audio-director`), offline voiced-dialogue bridging (`ef-voice-cast-bridge`), synchronized multi-track keyframe choreography (`ef-vfx-timeline`), headless Bevy tabletop ECS playback (`ef-bevy-table-3d`), and holographic summon shader/audio assets (`ef-vfx-summon`).

Companion specs: [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md) · [`ARENA_UX_AND_RULES_PARITY.md`](./ARENA_UX_AND_RULES_PARITY.md).

---

## 1. Unified Architecture

Every dramatic tabletop moment compiles from pure headless data with zero GPU or audio-device dependencies, ensuring identical determinism across native desktop hosts and `wasm32-unknown-unknown` builds.

```text
Rules / Match Event (ETB, Ultimate, Commander, Boss Phase 2, Token Swarm)
                                │
                                ▼
       ef-vfx-timeline::compile_choreography(kind, object_id, pace_mode)
        ├─ CompiledChoreography (sorted keyframes, blocking_duration_ms, FNV-1a digest)
        └─ ChoreographyPlayer::step_ms(dt_ms)  [single-fire chronological emission]
              ├── CameraBeat    ──▶ ef-bevy-table-3d (CommanderCameraRig / shake impulse)
              ├── VfxShader     ──▶ ef-vfx-summon (SummonPhase + WGSL shader passes)
              ├── RigClip       ──▶ ef-bevy-table-3d (rig_clip_spec / AnimClipState)
              ├── AudioSfx      ──▶ ef-audio-director (SFX bus, stinger, -6 dB ducking)
              └── VoiceLineCue  ──▶ ef-voice-cast-bridge (OmniVoice / Qwen3-TTS / subtitles)
```

### Shared Crate Responsibilities

| Crate | Primary Responsibility | Shared Types / Contracts |
| --- | --- | --- |
| `ef-vfx-timeline` | Compiles and steps deterministic 5-track keyframe timelines under 3 pace modes | `AnimationPaceMode`, `ChoreographyKind`, `KeyframeTrack`, `CompiledChoreography`, `ChoreographyPlayer`, `ChoreographySuiteReport` |
| `ef-bevy-table-3d` | Applies damped camera retargets, 150 ms clarity curves, and humanoid rig clip poses | `CommanderCameraRig`, `rig_clip_spec(AnimClipState)`, `VfxAuraBinding` |
| `ef-vfx-summon` | Supplies Path/Element HDR palettes, WGSL shaders, summon rail phases, and boss crossfades | `SummonPhase`, `HOLOGRAM_AVATAR_WGSL`, `SUMMON_CIRCLE_WGSL`, `WEAKNESS_BREAK_FLASH_WGSL`, `BossPhaseAudioDirector` |
| `ef-audio-director` | Manages adaptive HOYO-MiX combat state machine, `-6 dB` priority ducking, and stem licensing | Music states, SFX/voice ducking matrix, Commercial audio gate |
| `ef-voice-cast-bridge` | Resolves offline Voicebox cue manifests, engine-specific text formatting, and ReadAlong captions | `audio_cue_id`, OmniVoice tags, pronunciation lexicon, `Commercial` fallback UUID |

---

## 2. Adaptive HOYO-MiX Combat Music States

The music state machine operates on a single sample-locked transport clock shared across duel combat and story acts. State transitions quantize to the nearest bar boundary unless overridden by a high-priority stinger (`DEFAULT_STINGER_CROSSFADE_MS = 180 ms` in `ef-vfx-summon`).

| Combat State | Trigger Condition | Stem Layering | Crossfade Window |
| --- | --- | --- | --- |
| **AmbientExplore** | Pre-game lobby, deck/draft inspection, idle story framing | Room bed + gentle planar motif | `1,200 ms` |
| **TacticalNeutral** | Early turns, low stack depth, no lethal threats detected | Full loop bed, restrained percussion | `800 ms` |
| **CombatEscalation** | Active combat lane declared, `>= 3` spells on stack, or Commander summoned | Adds rhythmic pulse + brass/string counter-line | `500 ms` |
| **BossPhaseTwo** | `BossPhaseTwoTransition` triggered or `BossPhaseSaga` HP threshold crossed | Cuts/crossfades to Phase II stem overlaid with `boss-phase-2-shift` stinger (`DEFAULT_BOSS_CROSSFADE_MS = 1,200 ms`) | `180 ms` stinger / `1,200 ms` bed |
| **ClimaxLethal** | Lethal combat arrow bundle or Planeswalker Ultimate resolution | Peak harmonic layer with ducked tail during voiced declaration | `250 ms` |
| **VictoryOutro** | Match concluded or encounter cleared | Resolves into cadence outro stem; releases loop | `600 ms` |

---

## 3. Priority & `-6 dB` Sidechain Ducking Matrix

When multiple audio tracks overlap during a choreography timeline, bus attenuation follows strict deterministic priority so spoken cues and high-impact stingers stay intelligible without clipping.

| Active Trigger (Ducking Source) | Music Bus Gain | Ambience Bus Gain | Standard UI SFX Gain | Attack / Release |
| --- | --- | --- | --- | --- |
| **VoiceLineCue** (Commander, Boss, Planeswalker) | **`-6.0 dB`** (`DEFAULT_VOICE_DUCK_DB`) | **`-6.0 dB`** | `-3.0 dB` | `80 ms` / `320 ms` |
| **AudioSfx::MythicEtbCutIn** / Stinger | **`-6.0 dB`** | `-4.0 dB` | `0.0 dB` | `40 ms` / `280 ms` |
| **AudioSfx::PhaseShift** (`boss-phase-2-shift`) | **`-6.0 dB`** | **`-6.0 dB`** | `-2.0 dB` | `30 ms` / `450 ms` |
| **AudioSfx::CommanderVoiceLine** | **`-6.0 dB`** | `-4.0 dB` | `-2.0 dB` | `60 ms` / `300 ms` |
| **AudioSfx::CreatureHeavyThud** / **TriggerChime** | `0.0 dB` (no duck) | `0.0 dB` | `0.0 dB` | — |
| **Compact Skip Chime** (`InstantTacticalSkip`) | `0.0 dB` | `0.0 dB` | `0.0 dB` | Immediate one-shot |

Rules:
- Overlapping ducking requests apply the **deepest** (most negative) dB gain—attenuations never stack additively past the matrix ceiling.
- Every `duck_music_db` parameter emitted on `KeyframeTrack::AudioSfx` or `KeyframeTrack::VoiceLineCue` is validated finite by `ef_vfx_timeline::validate_choreography`.

---

## 4. `Commercial` vs `NonCommercial` Voice & Stem Gate

Both voice profiles and music stems enforce explicit licensing profiles that **fail closed** under commercial distribution.

| Profile | Wiki-Cloned Voices (`non_commercial_only: true`) | OmniVoice Weights | HOYO-MiX OST Stems | Behavior on Restricted Asset |
| --- | --- | --- | --- | --- |
| **`DistributionProfile::NonCommercial`** | Allowed | Allowed (retains 13 inline tags) | Allowed for offline/personal playback | Loads primary asset directly |
| **`DistributionProfile::Commercial`** | **Blocked** (fail-closed error) | Substituted with Apache-compatible designed voice | Swapped to licensed original cue or muted explicitly | Rejects restricted bundle; falls back deterministically |

Required fallback contract for every cast entry:
1. A self-contained `design_prompt` suitable for licensed voice synthesis.
2. The commercial-safe narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`).
3. Clean separation between dry `24 kHz` mono WAV masters and post-decode DSP `VocalFx` send buses (`None`, `AeonResonance`, `StellaronWhisper`, `RadioComm`, `DreamscapeEcho`, `SamArmor`, `ScepterTelemetry`).

---

## 5. OmniVoice Non-Verbal Tags & Pronunciation Lexicon

Each `VoiceLineCue` joins via its immutable `cue_id` to dual-engine text fields:
- **`text`**: Clean prose for ReadAlong subtitles, captions, and screen readers (zero bracketed tokens, zero phonetic respellings).
- **`omnivoice_performance_text`**: Retains approved inline non-verbal tokens plus longest-key-first, word-bounded pronunciation overrides.
- **`qwen_performance_text`**: Strips all 13 non-verbal tags cleanly and applies reader-friendly respellings.

### Exact 13 Supported OmniVoice Non-Verbal Tags

| # | Tag | Typical Choreography Context |
| --- | --- | --- |
| 1 | `[laughter]` | Trickster/Elation reveals and playful counters |
| 2 | `[sigh]` | Defeat reflections or weary upkeep triggers |
| 3 | `[confirmation-en]` | Planeswalker ultimate declaration (`PlaneswalkerUltimate`) |
| 4 | `[question-en]` | Diplomatic table offers and counter-bait |
| 5 | `[question-ah]` | Surprise trigger inspection |
| 6 | `[question-oh]` | Unexpected combo loop reaction |
| 7 | `[question-ei]` | Quick banter interruption |
| 8 | `[question-yi]` | Suspicious hidden-info check |
| 9 | `[surprise-ah]` | Mythic permanent entrance (`MythicEtbCutIn`) |
| 10 | `[surprise-oh]` | Sudden removal or board wipe |
| 11 | `[surprise-wa]` | Commander summon fanfare (`CommanderSummon`) |
| 12 | `[surprise-yo]` | Fast ambush / flash cast |
| 13 | `[dissatisfaction-hnn]` | Boss toughness shatter / phase shift (`BossPhaseTwoTransition`) |

### Pronunciation Lexicon Rules

1. **Longest-key-first matching:** Compound proper nouns and titles evaluate before shorter substrings to avoid partial replacement corruption.
2. **Word-boundary enforcement:** Overrides apply strictly on word boundaries so common English words are never mutated inside larger tokens.
3. **Engine isolation:** Phonetic markup never leaks into visible ReadAlong captions or accessibility labels.

---

## 6. Synchronized Keyframe Timelines (`ef-vfx-timeline`)

All five `ChoreographyKind` scenarios compile into chronologically sorted, FNV-1a digest-sealed `CompiledChoreography` timelines uniting five typed tracks (`CameraBeat`, `VfxShader`, `RigClip`, `AudioSfx`, `VoiceLineCue`).

| `ChoreographyKind` | Cinematic Duration | FastTurbo (`0.35x`) | Skip Blocking | Final Camera Focus | Final Rig Clip | Compact Skip Chime |
| --- | --- | --- | --- | --- | --- | --- |
| `MythicEtbCutIn` | `2,800 ms` | `980 ms` | `0 ms` | `Overview` | `Idle` | `SfxCue::MythicEtbCutIn` |
| `PlaneswalkerUltimate` | `3,600 ms` | `1,260 ms` | `0 ms` | `Overview` | `Idle` | `SfxCue::TriggerChime` |
| `CommanderSummon` | `2,400 ms` | `840 ms` | `0 ms` | `Overview` | `Idle` | `SfxCue::CommanderVoiceLine` |
| `BossPhaseTwoTransition` | `4,200 ms` | `1,470 ms` | `0 ms` | `CombatLane` | `CastChannel` | `SfxCue::PhaseShift` |
| `TokenSwarmSurge` | `1,800 ms` | `630 ms` | `0 ms` | `Overview` | `Idle` | `SfxCue::SwarmSplitClick` |

### Mythic ETB Cut-In Sequence (`2,800 ms` Cinematic)

```mermaid
sequenceDiagram
    participant T as ChoreographyPlayer
    participant C as CameraRig (ef-bevy-table-3d)
    participant V as VfxShader (ef-vfx-summon)
    participant R as RigClip (rig_clip_spec)
    participant A as AudioDirector / VoiceBridge

    Note over T: t = 0 ms (CardZoom)
    T->>C: CameraBeat InspectCard(id), shake=0.15
    T->>V: VfxShader summon_circle CardZoom (0.35)
    T->>R: RigClip SummonEntry (table_summon_entry)

    Note over T: t = 120 ms - 600 ms (Stinger & Voice)
    T->>A: AudioSfx MythicEtbCutIn (duck=-6 dB, stinger=mythic-etb-stinger)
    T->>V: t=450ms CircleIgnite (0.85)
    T->>A: t=600ms VoiceLineCue vo-mythic-etb-{id} [surprise-ah] (duck=-6 dB)

    Note over T: t = 950 ms - 1,750 ms (Hologram Peak)
    T->>V: t=950ms hologram_avatar HologramRise (1.00)
    T->>C: t=1650ms CameraBeat InspectCard(id), shake=0.45
    T->>A: t=1650ms AudioSfx CreatureHeavyThud (duck=-6 dB)
    T->>V: t=1750ms hologram_avatar BossRoar (0.95)

    Note over T: t = 2,250 ms - 2,800 ms (Settle)
    T->>V: t=2250ms TabletopReturn (0.40)
    T->>C: t=2300ms CameraBeat Overview, shake=0.0
    T->>R: t=2800ms RigClip Idle (table_idle)
    T->>V: t=2800ms hologram_avatar Completed (0.0)
```

### Boss Phase Two Transition Sequence (`4,200 ms` Cinematic)

```mermaid
sequenceDiagram
    participant T as ChoreographyPlayer
    participant C as CameraRig (ef-bevy-table-3d)
    participant V as VfxShader (ef-vfx-summon)
    participant R as RigClip (rig_clip_spec)
    participant A as AudioDirector / VoiceBridge

    Note over T: t = 0 ms - 150 ms (Toughness Shatter & Crossfade)
    T->>C: CameraBeat CombatLane, shake=0.30
    T->>V: VfxShader weakness_break_flash CardZoom (0.95)
    T->>R: RigClip TakeHit (table_take_hit)
    T->>A: t=150ms AudioSfx PhaseShift (duck=-6 dB, stinger=boss-phase-2-shift)

    Note over T: t = 750 ms - 1,800 ms (Phase II Materialization)
    T->>C: t=750ms CameraBeat InspectCard(id), shake=0.55
    T->>V: t=850ms summon_circle CircleIgnite (1.00)
    T->>A: t=1200ms VoiceLineCue vo-boss-phase2-{id} [dissatisfaction-hnn] (duck=-6 dB)
    T->>V: t=1800ms hologram_avatar HologramRise (1.00)

    Note over T: t = 2,350 ms - 2,400 ms (Boss Roar Impact)
    T->>R: t=2350ms RigClip UltimateBurst (table_ultimate_burst)
    T->>C: t=2400ms CameraBeat InspectCard(id), shake=0.85
    T->>V: t=2400ms weakness_break_flash BossRoar (1.00)
    T->>A: t=2400ms AudioSfx MythicEtbCutIn (duck=-6 dB)

    Note over T: t = 3,450 ms - 4,200 ms (Combat Lane Resume)
    T->>V: t=3450ms TabletopReturn (0.50)
    T->>C: t=3600ms CameraBeat CombatLane, shake=0.0
    T->>R: t=4200ms RigClip CastChannel (table_cast_channel)
    T->>V: t=4200ms hologram_avatar Completed (0.0)
```

---

## 7. Pace Modes & Competitive Play Guarantees

Every client may switch `AnimationPaceMode` locally without altering authoritative rules state, stack ordering, or deterministic replay hashes.

| Pace Mode | Duration Scaling | `blocking_duration_ms` | Keyframe Emission | Intended Audience |
| --- | --- | --- | --- | --- |
| **`Cinematic`** | `1.0×` | Equals full `total_duration_ms` | Complete 5-track sequence with camera pushes, shakes, VFX peaks, and voiced cues | Story campaign, casual Commander nights, showcase trailers |
| **`FastTurbo`** | `0.35×` (rounded, min `1 ms` for non-zero base) | Equals scaled `total_duration_ms` | Every beat preserved in identical chronological order at `35%` duration | Ranked best-of-three ladders, fast draft pods |
| **`InstantTacticalSkip`** | `0.0×` | **`0 ms` (hard invariant)** | Emits instant final `CameraBeat`, `VfxShader::Completed`, final `RigClip`, and one compact `AudioSfx` chime at `t = 0 ms` | Tournament play, high-APM combo loops, low-spec devices |

### Hard Invariants Verified by `validate_choreography` & Tests

1. **Zero blocking turn delay in skip mode:** `InstantTacticalSkip` fails validation (`TimelineError::SkipModeBlocks`) if `blocking_duration_ms != 0`.
2. **Instant final visual state:** Skipping never leaves a card stuck mid-dissolve or a camera orphaned on a zoom shot; resting `CameraFocusTarget`, `SummonPhase::Completed`, and `final_rig_clip()` all emit at `t = 0 ms`.
3. **Exact single-fire chronological emission:** `ChoreographyPlayer::step_ms(dt_ms)` emits every keyframe strictly once in monotonically non-decreasing `time_ms` order, even under `dt_ms = 0`, uneven frame steps, or `u64::MAX` saturation.
4. **Mid-sequence skip safety:** Calling `ChoreographyPlayer::flush_remaining()` jumps cleanly to completion and yields only unplayed keyframes so combo turns never stall.
5. **Cross-platform determinism:** A 64-bit FNV-1a digest covers timeline metadata and every track field (normalizing `-0.0` floats to `+0.0`), guaranteeing identical compilation results on native and `wasm32-unknown-unknown` targets.
