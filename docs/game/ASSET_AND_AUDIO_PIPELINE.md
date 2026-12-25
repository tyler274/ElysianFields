# Elysian Fields Asset, Shader, Audio & Streaming Pipeline

Authoritative technical specification for 3D card meshes, texture/font atlases, VRM/glTF avatar rigs, `avian3d 0.8` spring-bone physics, ARKit-to-VRM `VrmExpressionPose` blendshapes, holographic summon WGSL shader passes, Voicebox/`Stage3dAct` v1.0 audio bundles, HOYO-MiX boss-phase stem transitions, and `/elysianfields` `wasm32` streaming chunk budgets.

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md).

---

## 1. Pipeline Invariants

1. **Repo-relative POSIX paths only.** Every manifest asset path (`avatar_path`, `voicebox_zip`, texture atlas, audio chunk, stem track) uses forward slashes with zero leading `/`, drive letters, `..` traversal, or backslashes. Enforced by `ef-stage3d-core::validate_act`.
2. **Headless-safe metadata.** Asset IDs, `audio_cue_id` join keys, VFX cue enums, and `SoundEvent` records travel as pure data independent of GPU or audio devices.
3. **Dual-target parity.** Every asset ships a native high-fidelity profile and a constrained `wasm32-unknown-unknown` streaming profile under `/elysianfields` with graceful visual degradation and zero gameplay differences.
4. **Fail-closed licensing & Spoiler Firewall.** Voice profiles, music stems, card art, and captions carry explicit distribution-license flags (`non_commercial_only`) and volume gates (`valid_from` / `min_book`) checked before packaging or playback.

---

## 2. 3D Card Mesh, Texture Atlas & Mana/Keyrune Font Pipeline

### 2.1 Card Mesh Geometry & LODs

Cards share a single instanced bevelled-slab mesh family scaled to standard TCG proportions (`63 mm × 88 mm` normalized to world units with subtle physical thickness for stacked libraries and graveyards):

| LOD | Usage | Triangles / Card | Features |
| --- | --- | --- | --- |
| **`LOD0`** | Zoomed inspect card, holographic lift preview | `220`–`320` | Rounded corners, crisp edge bevels, dual-sided UV layout, foil/holo mask tangent frame |
| **`LOD1`** | Battlefield permanents, hand fan, stack rail | `84`–`120` | Simplified chamfered rim, single batched draw call per zone material |
| **`LOD2`** | Deck library bricks, opaque opponent `CardBack` stacks, exiled piles | `12`–`24` | Box proxy for bulk stacks with top-card face cap |

- **Material slots:** Max `2` material bindings per card (`front_face` atlas shader + `back_edge` shared cardstock PBR). Foil, Path tint, Toughness shield pulse, and tapped/stunned dim states execute via per-instance uniform attributes—never unique materials per card.
- **Hidden-info safety:** Opaque opponent slots and face-down permanents bind the shared `CardBack` UV region and carry zero art handle references until revealed by the authoritative server.

### 2.2 Texture Atlases & Compression Budgets

| Asset Class | Atlas Layout | Native Format & Max Size | `wasm32` Format & Max Size | Notes |
| --- | --- | --- | --- | --- |
| Card art plates (active duel set) | Dynamic `4 × 4` or `8 × 8` tiles per page (`512²` native / `256²` web tile) | **BC7** (desktop) / **ASTC 4×4** (Apple/mobile), `4096 × 4096` (~`21 MB` w/ mips) | **KTX2 / BasisU UASTC** (transcoded to BC7/ASTC/ETC2/RGBA), `2048 × 2048` (~`5.5 MB` w/ mips) | Only cards present in the active match/draft pool load into VRAM |
| Card frames, Path trims & foils | Single shared UI/frame atlas | **BC7** RGBA, `2048 × 2048` (~`5.3 MB`) | **KTX2 / BasisU**, `1024 × 1024` (~`1.3 MB`) | Packs border rarity masks, Roughness/Metalness/Holo ID channels |
| Shared `CardBack`, sleeves & dice | Single shared tabletop atlas | **BC7**, `1024 × 1024` (~`1.3 MB`) | **KTX2 / BasisU**, `512 × 512` (~`0.35 MB`) | Always resident inside core boot bundle |
| Arena tabletop & Parlor Car PBR | Albedo + ORM + Normal packed maps | **BC7 / BC5**, `2048 × 2048` per hero surface | **KTX2 / BasisU**, `1024 × 1024` per hero surface | Baked indirect lighting lightmaps cap at `1024²` web |

- **Mipmapping & anisotropy:** All card and tabletop textures generate full mip chains. Native defaults to `8×` anisotropic filtering; `wasm32` caps at `4×` (or `2×` on low-spec WebGL2 fallback) to preserve oblique tabletop text clarity.
- **Total active-duel texture VRAM ceiling:** `<= 192 MB` native desktop · `<= 64 MB` `wasm32`.

### 2.3 Mana & Keyrune / Path Set-Icon Font Pipeline

- **Format:** Vector glyphs compiled offline into **MSDF (Multi-Channel Signed Distance Field)** glyph atlases (`512 × 512` RGBA, `< 250 KB` compressed on web) paired with crisp monochrome fallback bitmaps for `AccessKit` / low-contrast displays.
- **Coverage:**
  - Color mana symbols (`W`, `U`, `B`, `R`, `G`, `C`), generic numerals (`0`–`20`, `X`), tap/untap glyphs, hybrid/split pips, and Commander tax badge.
  - Set Keyrune icons for all six planned planetary sets (`Herta Space Station`, `Jarilo-VI`, `Xianzhou Luofu`, `Penacony`, `Amphoreus`, `Planarcadia`).
  - `PathKind` glyphs (`Destruction`, `Hunt`, `Erudition`, `Harmony`, `Nihility`, `Preservation`, `Abundance`, `Remembrance`, `Elation`, `Propagation`) and `WeaknessElement` icons (`Physical`, `Fire`, `Ice`, `Lightning`, `Wind`, `Quantum`, `Imaginary`).
- **Accessibility:** Every icon renders with distinct geometric silhouette + colorblind-safe contrast and exposes a paired text token (e.g., `{U}`, `[Ice Weakness]`) to `AccessKit 0.24.1` semantic labels.

---

## 3. VRM/glTF Character Rig, Spring-Bone Physics & Blendshape Budgets

### 3.1 Humanoid Rig Tiers

Avatars load from repo-relative `CastEntry.avatar_path` assets conforming to **VRM 1.0 / glTF 2.0**. When an avatar file is missing or disabled by hardware tier, the client gracefully spawns a stylized holographic bust carrying the character's Path crest rather than panicking.

| Tier | Role | Triangles (Native / `wasm32`) | Skeleton Bones | Draw Calls / Avatar | Texture Budget |
| --- | --- | --- | --- | --- | --- |
| **Hero Rig** | Playable avatars, Stage3D leads, featured Ultimate cut-ins | `<= 28,000` / `<= 14,000` | `<= 96` (incl. spring bones) | `<= 6` | `2048²` / `1024²` KTX2 |
| **Boss / Elite Rig** | Multi-phase Boss Phase Saga transforms | `<= 42,000` / `<= 20,000` | `<= 128` | `<= 8` | `2048²` / `1024²` KTX2 |
| **Holographic Bust** | Fallback silhouette, distant 4p seat avatar, low-spec web | `<= 6,500` / `<= 3,500` | `<= 24` | `<= 2` | `512²` / `256²` mask |

- **Off-stage Frame Narrator (`StageZone::OffstageNarrator`):** Never spawns a foreground humanoid body blocking the stage; optional subtle theatrical mask silhouette / constellation particle motes pulse above the proscenium arch.

### 3.2 `avian3d 0.8` Spring-Bone Physics Budget

Hair strands, coat tails, ribbons, scarves, and floating ornaments run on constrained `avian3d 0.8` spring-bone chains evaluated on `FixedUpdate` decoupled from render FPS:

| Parameter | Native Desktop Ceiling | `wasm32` Ceiling | Notes |
| --- | --- | --- | --- |
| Active spring-bone chains / avatar | `<= 12` | `<= 6` | Excess chains bake into primary skeleton sway |
| Dynamic bones / chain | `<= 6` | `<= 4` | Fixed solver iterations (`4` native / `2` web) |
| Total active dynamic bones / scene | `<= 160` | `<= 64` | Hard cap across all visible avatars & summons |
| Spring-bone capsule/sphere colliders / avatar | `<= 8` | `<= 4` | Head, neck, torso, shoulders only |
| Update rate (`FixedUpdate`) | `60 Hz` | `30 Hz`–`60 Hz` | Sleeps cleanly when avatar is off-camera or paused |

### 3.3 ARKit-to-VRM `VrmExpressionPose` Blendshape Budget

`ef-stage3d-core::map_beat_to_vrm_pose(&BeatEntry)` deterministically maps `mood`, `intensity` (`0 | 1 | 2`), `nv_tags`, and incoming ARKit `blendshape_hint` weights into a normalized, finite, clamped `VrmExpressionPose` (`0.0..=1.0` expression weights; `head_nod_deg` and `head_tilt_deg` clamped to `±15.0°`):

| Channel Group | Exact Fields | Active Runtime Driver |
| --- | --- | --- |
| **Emotions (5)** | `happy`, `angry`, `sad`, `relaxed`, `surprised` | Beat `mood` + `intensity` + `nv_tags` + ARKit brow/eye/mouth hints |
| **Visemes (5)** | `aa`, `ih`, `ou`, `ee`, `oh` | Beat hints blended with live audio RMS/formant energy envelopes during active `audio_cue_id` playback |
| **Blink (1)** | `blink` | ARKit `eyeBlinkLeft`/`Right` + procedural blink timer (suppressed at peak surprise) |
| **Posture (2)** | `head_nod_deg`, `head_tilt_deg` | Clamped `[-15.0, +15.0]` upper-spine/head gesture offsets |

- **GPU morph-target budget:** Max `16` active non-zero morph targets evaluated simultaneously per Hero Rig (`<= 8` on `wasm32` / low-spec, prioritizing the `5` visemes + `blink` + dominant emotion). Unused morph targets compress out at export time (zero zero-delta bloat).
- **Live VTuber swap seam:** Because both offline Stage3D playback and optional future live ARKit/OSC streaming write the exact same `VrmExpressionPose` struct, avatar shaders and rig controllers never branch on input source.

---

## 4. Yu-Gi-Oh!-Style 3D Holographic Summon WGSL Shader Pass & VFX Triggers

### 4.1 WGSL Shader Pass Budget

High-impact creature summons, Trailblazer Ultimates, and Boss Phase Saga transforms materialize above their tabletop card slot via a custom multi-stage WGSL holographic pipeline:

| Pass | Purpose | Native Cost Target (`1280×720`) | `wasm32` Strategy |
| --- | --- | --- | --- |
| **Pass 1 — Projection Disc** | Rotating translucent Path-sigil rune ring unfolding beneath the elevated card | `<= 0.15 ms` (1 additive quad) | Enabled (single simplified radial shader) |
| **Pass 2 — Dissolve & Fresnel Body** | Vertical noise-masked materialization clip, glowing clip edge, dual-frequency scanlines, view-angle Fresnel rim tinted to `PathKind` / `ColorIdentity` | `<= 0.55 ms` per hero summon | Enabled for active focal target only |
| **Pass 3 — Chromatic Glitch / Rim Echo** | Subtle RGB fringe / twin-shell shimmer on Ultimate cut-in or Boss Phase transform | `<= 0.25 ms` (half-res shell) | Disabled on WebGL2 fallback; single-channel rim boost on WebGPU |
| **Pass 4 — Selective Emissive Bloom** | Soft halo on scanline peaks, charged Ultimate rings, and Weakness Break cracks | `<= 0.40 ms` | Half-resolution or baked additive sprite halo |

- **Simultaneous hologram caps:**
  - Native desktop: up to `4` full VRM/glTF holographic projections active concurrently (e.g., 4-player Commander face-off).
  - `wasm32` / low-spec: `1` active combat/cut-in hologram (up to `2` on capable WebGPU profiles); remaining permanents downgrade seamlessly to floating parallax card plates with zero gameplay delay.
- **Overdraw guard:** Depth-prepass write option or back-face culling prevents stacked translucent scanline shells from exceeding `3×` screen-region overdraw inside the projection cone.

### 4.2 Typed VFX Cue Triggers

Presentation effects listen exclusively to typed domain events emitted by the headless core—never ad-hoc string parsing or rules mutation inside shaders:

| Domain Event | Shader Uniform / VFX Response | Camera & Audio Pairing |
| --- | --- | --- |
| **Creature / Commander Summon** | Elevate card mesh via `avian3d` spring; drive `dissolve_t: 0.0 -> 1.0` over `450 ms`; unfold Path projection disc | Optional `CameraShot::DramaticPush` for mythics/commanders + entrance `audio_cue_id` |
| **`CombatVfxEvent::WeaknessBreak`** | Glass-shatter shard burst tinted to `WeaknessElement`; white Toughness bar fracture; brief `45 ms` hitstop & micro-shake | High-transient shatter SFX + element chime cue |
| **Ultimate Energy Ready / Fired** | Diegetic radial arc pulse (`current >= threshold`); full-height cut-in Fresnel flash; chromatic pulse | `DramaticPush` cut-in + voiced Ultimate line (`audio_cue_id`) |
| **Boss Phase Saga Transform** | Sweep arena lighting to next `lighting_mood`; dissolve old form downward, rematerialize Phase II/III rig; spawn fresh Toughness bar | `SoundCueType::BossPhase` bar-synced HOYO-MiX stem transition |
| **Spell Resolution / Counter** | Stack tether snap + dissolve pulse; ripple shockwave on affected permanent or player avatar | Crisp resolve/negate SFX with zero priority stall |

---

## 5. Voicebox 24 kHz WAV / M4B & `Stage3dAct` v1.0 Bundle Contract

### 5.1 Single Join Key & Bundle Artifacts

Every `Stage3dAct` v1.0 (`*.stage3d.json`) beat binds three synchronized artifacts via an immutable **`audio_cue_id`**:

1. **`Stage3dAct` Beat (`beats[].audio_cue_id`)** — `stage_zone`, `stereo_pan`, `camera_shot`, `lighting_mood`, `mood`, `intensity`, `pace`, `pause_ms`, `nv_tags`, `blendshape_hint`, `vocal_fx`, and script fields.
2. **Voicebox Audio Chunk (`studio_snapshot.json` `chunk_id`)** — exact sample duration (ms), voice profile UUID, and waveform payload.
3. **ReadAlong Caption Bundle** — clean `beat.text` with character-offset timing spans for frame-accurate subtitle highlighting and click-to-seek.

### 5.2 Audio Master & Delivery Formats

| Artifact | Format | Sample Rate / Channels | Target Use |
| --- | --- | --- | --- |
| **Voicebox chunk master** | PCM WAV (`.wav`), `16-bit` or `24-bit` | `24 kHz`, mono | Canonical synthesis & timing source (`pause_ms`: `0` / `120` / `250` / `500`) |
| **Act / Book archive** | M4B chaptered audiobook (`.m4b`, AAC-LC) | `24 kHz`–`48 kHz`, mono/stereo | Offline long-form playback with embedded chapter markers & ReadAlong timing map |
| **Native game runtime pack** | Compressed Opus (`.opus`/`.ogg`) or FLAC | `24 kHz` voice / `48 kHz` music | Low-latency spatial bus playback via `VocalFx` DSP sends |
| **`wasm32` streaming pack** | Chunked Opus (`.ogg`/`.webm`) | `24 kHz` voice (`32`–`48 kbps` mono) / `48 kHz` stems (`96`–`128 kbps` stereo) | Progressive HTTP range / chunk streaming under `/elysianfields` |

### 5.3 Dual-Engine TTS Performance Text Contract

| Field | Consumer | Rules |
| --- | --- | --- |
| `text` | Print captions, ReadAlong subtitles, `AccessKit` screen readers | Clean prose only; zero bracketed tags, zero phonetic respellings |
| `omnivoice_performance_text` | **OmniVoice** (`NonCommercial` profile) | Retains exact inline `[...]` non-verbal tokens + longest-key-first word-bounded phoneme overrides |
| `qwen_performance_text` | **Qwen3-TTS** (and non-OmniVoice fallbacks) | Strips all 13 non-verbal tags cleanly + applies reader-friendly respellings |
| `qwen_instruct` | **Qwen3-TTS** acting prompt | Synthesizes cast `style`, `mood`, `intensity`, `pace`, and physical gesture cues |

**Exact 13 OmniVoice Non-Verbal Tags** (all other bracketed expression tokens are rejected during validation and stripped on fallback engines):

1. `[laughter]`
2. `[sigh]`
3. `[confirmation-en]`
4. `[question-en]`
5. `[question-ah]`
6. `[question-oh]`
7. `[question-ei]`
8. `[question-yi]`
9. `[surprise-ah]`
10. `[surprise-oh]`
11. `[surprise-wa]`
12. `[surprise-yo]`
13. `[dissatisfaction-hnn]`

**DSP `VocalFx` Send Buses:** `None`, `AeonResonance`, `StellaronWhisper`, `RadioComm`, `DreamscapeEcho`, `SamArmor`, `ScepterTelemetry` — applied on the voice output bus post-decode so raw `24 kHz` WAV masters remain dry and reusable.

### 5.4 `DistributionProfile::Commercial` Fail-Closed Gate

- **`NonCommercial`:** Permits wiki-cloned voice profiles (`non_commercial_only: true`) and OmniVoice personal/non-commercial weights.
- **`Commercial` (fail-closed):** `ef-stage3d-core::validate_act` returns a blocking `CommercialVoiceLicenseViolation` error if **any** `CastEntry` sets `non_commercial_only: true`. Packaging and playback refuse to proceed—never silently shipping restricted voices.
- **Required fallback contract:** Every cast manifest includes an Apache-compatible designed-voice `design_prompt` **and** the commercial-safe narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) so switching profiles swaps cleanly and deterministically.
- **Validation gates enforced before bundle emission:** `schema_version == "1.0"`, unique `cast.id` / `scenes.scene_id`, valid foreign keys on every beat, finite `stereo_pan` in `-1.0..=1.0`, `intensity <= 2`, finite `blendshape_hint` weights in `0.0..=1.0`, repo-relative POSIX paths, and early-volume Spoiler Firewall (`book-01`..`book-04b`, `n1-*`..`n4-*`, `nc*`).

---

## 6. HOYO-MiX Boss-Phase Loop / Stinger Stem Transitions

The `SoundEvent` timeline (`SoundCueType`: `Sfx`, `Amb`, `Music`, `BossPhase`) drives a sample-locked stem mixer shared identically by the 3D Duel Arena and the Stage3D Theater:

- **Synchronized multi-phase stems:** Each boss encounter declares sample-locked loop stems (`phase: 1`, `phase: 2`, `phase: 3`, plus ambient room bed) running on one transport clock, with authored **bar-boundary** loop points and optional **transition stingers** (`intro`, `phase_shift_1_2`, `phase_shift_2_3`, `break_drop`, `victory_outro`).
- **Transition choreography:**
  - Receiving `SoundCueType::BossPhase { phase: Some(n), track_id, .. }` schedules a bar-quantized crossfade or immediate stinger-bridged cut (`fade_ms`, default `250 ms`–`800 ms` crossfade; immediate transient hit for dramatic Weakness Break drops).
  - Non-boss ambient beds crossfade smoothly between `StageZone` / `lighting_mood` shifts without audible seam clicks.
- **Dialogue ducking:** Active `audio_cue_id` voice chunks apply smooth sidechain attenuation (`duck_db`, typically `-6 dB` to `-10 dB` with `80 ms` attack / `320 ms` release) across `Music` and `Amb` buses so narration and battle banter stay crystal clear.
- **Commercial stem parity:** Like voice profiles, every stem carries explicit commercial licensing metadata. Under `DistributionProfile::Commercial`, restricted non-commercial OST stems swap to original/licensed fallback cues or cleanly mute with an explicit manifest flag—zero accidental bundling.
- **Headless invariance:** Headless tests, `ef-qa-soak`, and authoritative servers emit and validate typed `SoundEvent` values without initializing any audio device.

---

## 7. `/elysianfields` `wasm32` Streaming Chunk Budgets

The web client serves from `/elysianfields` using tiered progressive streaming (`strip = "symbols"`, `lto = "thin"`, compressed transfer encoding) so first interaction stays fast without pre-downloading the entire campaign.

### 7.1 Chunk Size & Latency Budgets

| Tier / Chunk | Contents | Compressed Transfer Budget (Brotli/Gzip) | Load Trigger |
| --- | --- | --- | --- |
| **Tier 0 — Boot Shell** | HTML loader, core `.wasm` binary, minimal JS bridge, MSDF mana/UI font, `CardBack` atlas | `<= 8.0 MB` total (`<= 5.5 MB` `.wasm` target) | Immediate on `/elysianfields` visit (first frame `<= 3.0 s` on broadband) |
| **Tier 1 — Active Arena Core** | Card mesh LODs, frame atlas, tabletop PBR, core SFX bank, UI chrome | `<= 6.0 MB` | Background preload after shell paint; blocks duel entry only until ready |
| **Tier 2 — Active Duel Card Pack** | Card art atlas page(s) for cards in current pod/deck/draft pool | `<= 3.0 MB` / pack | Fetched on match/draft lock-in (never loads unrelated sets) |
| **Tier 3 — Act / Stage3D Bundle** | One `*.stage3d.json`, ReadAlong spans, compressed `24 kHz` voice chunks (`32`–`48 kbps` Opus), active character VRM/bust | `<= 4.0 MB` initial window (`<= 2.0 MB` / subsequent beat batch) | Prefetched per scene; streams ahead `>= 2` beats before cursor |
| **Tier 4 — Music Stem Chunk** | Active planar ambient loop + current boss phase stem (`96`–`128 kbps` Opus) | `<= 2.5 MB` / stem | Streamed progressively; next boss phase stem prefetches at `50%` Phase HP / final Saga chapter |

### 7.2 Resident Memory & Cache Eviction Policy

- **Total browser heap + GPU memory ceiling:** `<= 256 MB` active working set (`<= 64 MB` textures, `<= 48 MB` decoded audio rings, `<= 32 MB` VRM geometry/morphs, remainder ECS + WebAssembly linear memory).
- **LRU eviction:** Inactive Stage3D scene voice buffers, prior planetary set atlases, and retired boss-phase decoded PCM rings evict automatically on `ShellMode` transitions; raw compressed chunks may persist in browser Cache API keyed by content hash for instant repeat visits.
- **Graceful degraded startup:** If optional Tier 3 avatar rigs or Tier 4 music stems time out or fail license checks, the duel or stage act remains 100% playable using holographic busts, crisp captions, and clean silence/fallback audio—never deadlocking gameplay.
- **CI alignment:** Release `wasm32` optimization and post-processing must remain within the `240 s` `rust-wasm` and `client_only_merge_secs` budgets documented in workspace CI budgets (`docs/ci/budgets.json`).
