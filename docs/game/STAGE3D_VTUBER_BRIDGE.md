# Stage3D VTuber & Audio Bridge Contract

Integration specification connecting the headless **`ef-stage3d-core`** interchange layer (`Stage3dAct` v1.0 / `*.stage3d.json`) to the Bevy 3D Animated Stage Play Theater, holographic Duel Arena summons, VTuber/VRM avatar rigs, dual-engine TTS pipelines, and dynamic HOYO-MiX boss-phase audio transitions.

---

## 1. End-to-End Pipeline

```mermaid
flowchart LR
    MANIFEST["*.stage3d.json\n(Stage3dAct v1.0)"]
    CORE["ef-stage3d-core\nSchema validation,\nSpoiler Firewall,\nLicensing Gate"]
    VRM_MAP["map_beat_to_vrm_pose\nARKit -> VrmExpressionPose\n+ head posture hints"]
    AUDIO["Audio Sync Engine\n1:1 audio_cue_id join\n(Voicebox / ReadAlong)"]
    RIG["Bevy 3D Stage & VRM Rig\nBlendshapes, visemes,\navian3d spring-bones"]
    MIX["HOYO-MiX Stem Mixer\n@sfx / @amb / @music /\n@boss_phase transitions"]

    MANIFEST --> CORE
    CORE -->|"Validated beats"| VRM_MAP
    CORE -->|"Validated beats"| AUDIO
    CORE -->|"SoundEvents"| MIX
    VRM_MAP --> RIG
    AUDIO -->|"Active cue timestamp\n+ phoneme energy"| RIG
    AUDIO -->|"Dialogue ducking\nenvelope (duck_db)"| MIX
```

---

## 2. Consuming `Stage3dAct` v1.0 via `ef-stage3d-core`

Every staged act enters the runtime exclusively through `ef-stage3d-core::validate_act` and `ef-stage3d-core::check_spoiler_firewall`. No client loader may deserialize raw JSON straight into render entities.

### 2.1 Structural & Safety Gates

| Check | Contract | Failure Behavior |
| --- | --- | --- |
| `schema_version` | Must equal `"1.0"` | Reject manifest with typed error |
| Asset paths (`voicebox_zip`, `avatar_path`) | Repo-relative POSIX paths only; forbid leading `/`, drive letters, `..` traversal, and backslashes | Fail fast; zero filesystem escape |
| Foreign keys | Every `beat.scene_id` exists in `act.scenes`; every `beat.speaker` exists in `act.cast` | Reject manifest before curtain rise |
| Numeric ranges | `stereo_pan` finite in `-1.0..=1.0`; `intensity <= 2`; all `blendshape_hint` weights finite in `0.0..=1.0` | Reject manifest; zero `NaN` propagation |
| Distribution license | `DistributionProfile::Commercial` fails closed if any `CastEntry` sets `non_commercial_only: true` | Abort load; require clean designed/preset voice fallback |
| Spoiler Firewall | For early volumes (`book-01`..`book-04b`, `n1-*`..`n4-*`, `nc*`), reject restricted late-arc identity tokens in titles, scenes, and beat text | Halt presentation; prevent early narrative leak |

### 2.2 Deterministic Blocking & Camera Grammar

`ef-stage3d-core` defines exact typed enums matching the v1.0 interchange format:

- **`StageZone`**: `OffstageNarrator` (`pan: 0.0`), `Center` (`0.0`), `StageLeft` (`-0.35`), `StageRight` (`+0.35`), `Upstage` (`0.0`).
- **`CameraShot`**: `NarratorOverlook`, `WideEstablish`, `MediumTwoShot`, `CloseupDialogue`, `DramaticPush`.
- **`Mood`**: `Neutral`, `Relief`, `Suspicion`, `Joy`, `Fear`, `Anger`, `Sadness` (paired with `intensity: 0 | 1 | 2` and `Pace`: `Slow | Normal | Fast`).
- **`VocalFx`**: `None`, `AeonResonance`, `StellaronWhisper`, `RadioComm`, `DreamscapeEcho`, `SamArmor`, `ScepterTelemetry` — routed to DSP send buses on the voice channel.

---

## 3. 1:1 `audio_cue_id` ↔ Voicebox / ReadAlong Synchronization

Every `BeatEntry` carries an immutable `audio_cue_id` that serves as the **single join key** across three artifacts:

1. **`Stage3dAct` Beat (`beats[].audio_cue_id`)** — blocking, lighting, camera shot, facial expression, and attached sound events.
2. **Voicebox Audio Chunk (`studio_snapshot.json` `chunk_id`)** — pre-baked waveform segment, exact duration in ms, and voice profile UUID.
3. **ReadAlong Caption Bundle** — clean print/subtitle text (`beat.text`) with character-offset timing spans for frame-accurate caption highlighting and click-to-seek playback.

Because all three share the exact cue ID, the runtime drives camera cuts, VRM expressions, subtitle highlights, and pause pads (`pause_ms`: `0` / `120` / `250` / `500`) from the audio clock directly—zero heuristic re-alignment required.

---

## 4. Dual-Engine TTS Contract

Each `BeatEntry` supports two distinct TTS engines cleanly separated from reader-facing caption text (`beat.text`):

| Field | Engine Target | Tag & Pronunciation Handling |
| --- | --- | --- |
| `text` | Print captions, subtitles, `AccessKit` screen readers | Clean prose only; zero bracketed tags, zero phonetic respellings |
| `omnivoice_performance_text` | **OmniVoice** (`NonCommercial` profile) | Retains exact inline `[...]` non-verbal tokens + longest-key-first word-bounded phoneme overrides |
| `qwen_performance_text` | **Qwen3-TTS** (and non-OmniVoice fallbacks) | Strips all 13 non-verbal tags cleanly + applies reader-friendly respelling substitutions |
| `qwen_instruct` | **Qwen3-TTS** acting direction | Combines cast `style`, `mood`, `intensity`, `pace`, and physical gesture cue |

### 4.1 Exact 13 OmniVoice Non-Verbal Tags

Only the following 13 registered non-verbal tags are valid inside `nv_tags` and `omnivoice_performance_text`. Every other bracketed expression token is rejected by validation and stripped by fallback engines:

1. `[laughter]` (`laughter`)
2. `[sigh]` (`sigh`)
3. `[confirmation-en]` (`confirmation-en`)
4. `[question-en]` (`question-en`)
5. `[question-ah]` (`question-ah`)
6. `[question-oh]` (`question-oh`)
7. `[question-ei]` (`question-ei`)
8. `[question-yi]` (`question-yi`)
9. `[surprise-ah]` (`surprise-ah`)
10. `[surprise-oh]` (`surprise-oh`)
11. `[surprise-wa]` (`surprise-wa`)
12. `[surprise-yo]` (`surprise-yo`)
13. `[dissatisfaction-hnn]` (`dissatisfaction-hnn`)

> **Dramatic Restraint:** Comedic or breathy non-verbal tags are reserved for banter and physical turns; solemn grief or mythic moments rely on `pause_ms` dead air and targeted `VocalFx` buses instead.

### 4.2 Commercial Fail-Closed Voice Licensing Gate

- **Two explicit profiles (`DistributionProfile`):**
  - `NonCommercial` — Permits wiki-cloned voice profiles (`non_commercial_only: true`) and OmniVoice weights where licensed for personal/non-commercial playback.
  - `Commercial` — **Fails closed.** If any `CastEntry` carries `non_commercial_only: true`, `validate_act` returns a blocking error and the runtime refuses to play or package that asset.
- **Required fallback contract:** Every cast member manifest ships both an Apache-compatible designed-voice `design_prompt` and a commercial-safe narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) so switching to `DistributionProfile::Commercial` swaps cleanly rather than degrading silently into unlicensed audio.

---

## 5. VRM / glTF Avatar Rig & VTuber Integration

### 5.1 Rig & Physics Architecture

- **Mesh & Skeleton:** Standard **VRM 1.0 / glTF 2.0** humanoid avatars loaded from repo-relative `avatar_path` assets. Missing avatar assets fall back gracefully to a stylized holographic bust silhouette carrying the character's Path crest rather than panicking.
- **Secondary Motion (Spring Bones):** Hair strands, ribbons, coats, scarves, and floating ornaments attach to constrained **`avian3d 0.8` spring-bone chains** running on a fixed timestep, imparting natural inertia during `CameraShot::DramaticPush` cuts, card-summon gusts, and subtle breathing idle sway.
- **Off-Stage Frame Narrator:** `StageZone::OffstageNarrator` renders no foreground body blocking the scene; optional subtle theatrical mask silhouette or floating constellation particle motes pulse above the proscenium arch during narration beats.

### 5.2 Deterministic ARKit-to-VRM Mapping (`VrmExpressionPose`)

`ef-stage3d-core::map_beat_to_vrm_pose(&BeatEntry)` transforms `mood`, `intensity`, `nv_tags`, and ARKit `blendshape_hint` weights into a normalized, clamped (`0.0..=1.0`) `VrmExpressionPose`:

| VRM Field | Primary Inputs (Mood / NV Tag / ARKit Hint) | Runtime Usage |
| --- | --- | --- |
| `happy` | `Mood::Joy`, `Mood::Relief`, `[laughter]`, `mouthSmileLeft`/`Right` | Smile & cheek lift |
| `angry` | `Mood::Anger`, `[dissatisfaction-hnn]`, `browDownLeft`/`Right` | Furrowed brows & jaw tension |
| `sad` | `Mood::Sadness`, `[sigh]`, inner brow raise | Softened eyes & downcast lid |
| `relaxed` | `Mood::Neutral` (low intensity), `[confirmation-en]` | Calm breathing posture |
| `surprised` | `Mood::Fear`, `[surprise-ah/oh/wa/yo]`, `[question-*]` | Widened eyes & raised brows |
| `aa`, `ih`, `ou`, `ee`, `oh` | `jawOpen`, `mouthFunnel`, `mouthPucker` + live audio envelope | Frame-accurate lip-sync visemes |
| `blink` | `eyeBlinkLeft`/`Right` + procedural blink timer (suppressed at peak surprise) | Natural eye life |
| `head_nod_deg`, `head_tilt_deg` | `Mood`, `[confirmation-en]`, `[question-*]`, `intensity` | Subtle upper-spine/head gesture |

During active audio playback, the audio engine blends the beat's baseline `VrmExpressionPose` with live RMS/formant energy envelopes to drive responsive `aa`/`ih`/`ou`/`ee`/`oh` mouth articulation—without requiring external webcam tracking. Optional live VTuber mode swaps the local driver input to an incoming ARKit/OSC pose stream feeding the exact same `VrmExpressionPose` struct.

---

## 6. Yu-Gi-Oh!-Style 3D Holographic Summon Staging

When a high-impact creature, Trailblazer Ultimate, or Boss Phase enters the 3D Duel Arena, the arena bridges directly into the Stage3D avatar rig:

1. **Card Elevation:** The card mesh lifts vertically off the tabletop slot via `avian3d 0.8` spring targets while a translucent Path-sigil projection disc unfolds beneath it.
2. **Holographic Materialization:** If the card's `CardDefId` maps to a VRM/glTF rig (or holographic bust), the mesh dissolves upward using a Fresnel scanline shader tinted to the card's `PathKind` / `ColorIdentity`.
3. **Entrance Camera & Voice Beat:** Optional entrance cue spawns a short `DramaticPush` framing pass, triggers the character's mapped `VrmExpressionPose`, and fires its linked `audio_cue_id` battle line before settling cleanly back to tabletop combat framing.
4. **Performance Budget & Fallback:** Simultaneous holographic projections cap at active combat focal targets on `wasm32` / low-spec profiles, cleanly downgrading distant permanents to floating parallax card plates with zero gameplay delay.

---

## 7. Dynamic HOYO-MiX Boss-Phase Audio Transitions

The `SoundEvent` queue (`SoundCueType`: `Sfx`, `Amb`, `Music`, `BossPhase`) drives a beat-synchronized stem mixer shared between both the Stage Play Theater and the 3D Duel Arena:

- **Stem Layers:** Each boss encounter declares an array of synced musical stems (`phase: 1`, `phase: 2`, `phase: 3`, plus ambient room bed). Stems remain sample-locked on a common transport clock so phase switches happen on the nearest musical bar boundary or dramatic stinger hit (`fade_ms`).
- **Dialogue Ducking:** Whenever an active `audio_cue_id` voice chunk plays, the mixer applies the event's `duck_db` envelope smoothly across the `Music` and `Amb` buses, keeping spoken dialogue intelligible at full dynamic range.
- **Commercial Asset Parity:** Like voice profiles, music stems carry explicit commercial/non-commercial metadata flags. `DistributionProfile::Commercial` swaps non-commercial OST stems to licensed/original fallback cues or cleanly mutes them with explicit manifest status—never bundling restricted recordings into commercial builds.
- **Decoupled Headless Execution:** Headless rule tests and multiplayer servers emit and validate `SoundEvent` records as plain typed values without initializing any audio device.
