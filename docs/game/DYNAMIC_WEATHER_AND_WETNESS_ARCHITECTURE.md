# Dynamic Weather, PBR Wetness, and Stereo Audio Architecture

Pure-ASCII design and architecture specification for the three-crate dynamic
weather and surface-wetness pipeline in Elysian Fields (`G110`), spanning
headless simulation (`crates/bevy-weather-core`), clean-room Bevy `0.20.1` WESL
shaders (`crates/bevy-wesl-wetness`), and deterministic 24 kHz stereo weather
audio (`crates/ef-audio-playback-bridge/src/weather_audio.rs`).

Companion specs: [`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md),
[`KINETIC_AUDIO_AND_HSR_NARRATOR_BRIDGE.md`](./KINETIC_AUDIO_AND_HSR_NARRATOR_BRIDGE.md),
[`WESL_MARSCHNER_HAIR_RENDERING.md`](./WESL_MARSCHNER_HAIR_RENDERING.md),
[`RTX4090_HAIR_MARSCHNER_PROOF.md`](./RTX4090_HAIR_MARSCHNER_PROOF.md),
and [`FORMAL_VERIFICATION_STANDARDS.md`](./FORMAL_VERIFICATION_STANDARDS.md).

---

## 1. Visual Reference Observations (Silver Palace `5q6EFpQPoos`)

Live inspection of the Silver Palace showcase (`5q6EFpQPoos`) establishes the
visual target for rain-soaked stylized characters standing inside overcast
European-style streets. Elysian Fields reproduces these optical cues using
clean-room Lagarde PBR math and original shader code with zero proprietary
assets or trademarks.

| Surface / Atmospheric Region | Observed Optical Cue | Clean-Room Implementation Target |
| --- | --- | --- |
| **Anime Face** | Matte, soft cel-shaded skin with minimal harsh specular hotspots; rain never breaks readable facial contour | Configurable `face_wetness_mask` suppresses clearcoat film strength over the face while preserving soft diffuse tone |
| **Neck, Collarbones, Shoulders, Upper Chest, Cleavage, Arms** | Glossy low-roughness clearcoat water sheen contrasting sharply against the matte face | Full-strength `IOR = 1.333` dielectric water film with concave pooling masks (`clavicle_pool`, `cleavage_channel_flux`) |
| **Bust Curve into Neckline Lace** | Fine micro-normal specular breakup along curved skin transitioning directly into damp lace trim | Gravity-projected tangent rivulet beads with trailing low-roughness wakes handing off into `bodice_wicking_level` |
| **Soaked Black Satin Corset** | Deeply darkened charcoal-black base with crisp vertical specular ribs along structural boning channels | `SATIN_BONING` branch pairs darkened low-porosity base albedo with sharp anisotropic clearcoat ribs on boning/seams |
| **Crimson Ruffles & Woven Cloth** | Rich, darkened crimson saturation with softer broad damp sheen instead of mirror highlights | `POROUS_CLOTH` branch models water-filled inter-fiber darkening, chroma boost, and slower evaporation |
| **Wet Cobblestone Ground** | Darkened stone mortar/blocks, height-masked flat puddles, crisp sky and warm street-lamp grazing reflections | `wet_ground_puddles.wesl` with animated concentric Voronoi raindrop ripples and grazing Fresnel reflection |
| **Atmosphere & Rain** | Dense overcast fog haze softening midground silhouettes plus subtle slanted rain streaks | Native Bevy `0.20.1` fog/atmosphere components paired with wind-slanted `rain_streaks_lightning.wesl` ribbons |

---

## 2. Three-Crate Modular Topology

```mermaid
flowchart LR
    CORE["bevy-weather-core\n(State, Lightning, Wetness ODE,\n5 Zero-Escape Kani Proofs)"]
    WESL["bevy-wesl-wetness\n(3 WESL Shaders, 10 naga Permutations,\nCPU Parity Reference)"]
    AUDIO["ef-audio-playback-bridge::weather_audio\n(24 kHz Stereo Rain, Wind, 343 m/s Thunder,\nDrip Foley, FNV-1a WAV)"]
    BEVY["Bevy 0.20.1 + bevy_solari\n(VolumetricFog, FogVolume, DistanceFog,\nDirectionalLight, Atmosphere, ExtendedMaterial)"]

    CORE -->|"Wetness ODE -> Uniform Bridge"| WESL
    CORE -->|"ThunderEvent (343.0 m/s) +\nWeatherDirector params"| AUDIO
    CORE -->|"Native lighting & fog sync"| BEVY
    WESL -->|"ExtendedMaterial / WESL passes +\nreactive masks"| BEVY
```

Every crate enforces `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`
compatibility on core libraries, pure ASCII sources, zero live network calls,
and zero AI attribution.

---

## 3. Native Bevy `0.20.1` and `bevy_solari` Integration Plan

Following the reuse-before-extension rule documented in
[`SOLARI_020_LIGHTING_AND_PSR.md`](./SOLARI_020_LIGHTING_AND_PSR.md), weather
integration composes upstream Bevy `0.20.1` types directly instead of
duplicating built-in rendering passes:

| Layer | Upstream Bevy `0.20.1` Primitive | Weather Pipeline Binding |
| --- | --- | --- |
| **Volumetric Scattering** | `VolumetricFog`, `FogVolume`, `VolumetricLight` | Driven by `WeatherDirector` (`fog_density`, `fog_height_falloff`, `ambient_lux`); guarded so headless `MinimalPlugins` runs cleanly without render resources |
| **Distance Haze** | `DistanceFog` | Smoothly crossfades extinction color and falloff across all 8 presets (`Clear`, `Overcast`, `Drizzle`, `Downpour`, `Thunderstorm`, `DenseFog`, `Blizzard`, `AshStorm`) |
| **Key Lighting & Sky** | `DirectionalLight`, `Atmosphere` | Modulates `sun_color_rgb`, irradiance, and lightning return-stroke spikes (clamped strictly under `REDUCED_MOTION` with `>= 0.6 s` cooldown) |
| **Surface Materials** | `ExtendedMaterial` + WESL (`character_wetness_rivulets.wesl`, `wet_ground_puddles.wesl`, `rain_streaks_lightning.wesl`) | Consumes byte-exact uniform buffers validated against `naga 30.0.2` struct reflection |

### 3.1 Wetness ODE to Uniform Buffer Bridge

Each fixed simulation tick updates per-entity `CharacterWetnessState` in
`bevy-weather-core` and uploads packed GPU uniforms in `bevy-wesl-wetness`:

- `WetnessMaterialUniforms`: carries `shoulder_wetness`, `upper_chest_wetness`,
  `clavicle_pool`, `cleavage_channel_flux`, `bodice_wicking_level`,
  `skirt_hem_wetness`, `face_exposure_mask`, normalized gravity vector, and
  simulation time for animated rivulet droplets.
- `PuddleUniforms`: carries `ground_puddle_wetness`, cobblestone height
  threshold, wind vector, ripple clock, and reflection Fresnel scale.
- `WeatherFxUniforms`: carries rain streak slant velocity, streak opacity,
  fog attenuation, and lightning core/corona HDR emissive intensity.

### 3.2 Temporal Denoiser Reactive Masks and Roughness Demodulation

Animated water films, scrolling skin rivulets, and expanding puddle ripples
create rapid specular radiance fluctuations without matching geometric motion
vectors. Under neural or spatiotemporal denoisers (DLSS-RR v4.5, SVGF/NRD),
leaving raw specular history unguarded smears beads into muddy trails:

- **Reactive mask output**: rivulet beads, puddle ripple crests, and slanted
  rain streaks elevate the per-pixel reactive mask weight so temporal
  accumulation resets faster on crisp moving glints while static wet stone
  retains low-noise stability.
- **Roughness demodulation**: low-roughness clearcoat water lobes (`IOR = 1.333`)
  supply demodulated clearcoat roughness to guide buffers separately from
  underlying matte skin or porous fabric roughness, preventing glossy
  collarbone highlights from bleeding into the matte anime face or woven cloth.
- **Non-specular motion vectors**: base geometry velocity remains strictly
  non-specular so sliding Fresnel sky reflections on cobblestone puddles never
  corrupt temporal reprojection.

---

## 4. Lagarde PBR Wetness Mathematics

### 4.1 Porous vs Non-Porous Albedo Darkening and Roughness Collapse

Water fills microscopic air voids inside porous surfaces (woven cloth, lace,
unsealed stone), increasing internal total reflection and path length before
light exits. Following Sebastien Lagarde's real-time wetness formulation:

```text
// Porosity p in [0, 1], local wetness w in [0, 1]
effective_wet = clamp(w * (1.0 - occlusion), 0.0, 1.0)
porosity_dark = mix(1.0, 1.0 - 0.65 * p, effective_wet)

// Diffuse darkening + saturation boost in linear RGB
c_dark  = albedo_linear * porosity_dark
c_boost = pow(max(c_dark, vec3(0.0001)), vec3(1.0 + 0.35 * p * effective_wet))
albedo_wet = mix(albedo_linear, c_boost, effective_wet)

// Non-porous water film lowers surface roughness sharply toward mirror gloss
roughness_wet = mix(base_roughness, mix(0.04, 0.22, p), effective_wet)
```

- **Non-porous / coated materials** (`p ~ 0.05..0.20`: wet skin clearcoat,
  satin corset boning, varnished armor): minimal darkening with a sharp
  dielectric clearcoat (`IOR = 1.333`, normal-incidence `F0 = ((1.333 - 1) /
  (1.333 + 1))^2 ~ 0.020`).
- **Porous materials** (`p ~ 0.65..0.95`: crimson ruffles, lace trim, matte
  wool coat, unsealed mortar): strong albedo darkening, richer chroma, softer
  damp sheen, and high moisture retention.

### 4.2 Gravity-Projected Tangent Rivulets

Water droplets slide along the steepest downhill direction projected onto the
local surface tangent plane:

```text
g = vec3(0.0, -1.0, 0.0)
g_proj = g - dot(g, N) * N
g_tangent = g_proj / max(length(g_proj), 0.0001)
slope_weight = saturate(length(g_proj))
```

Animated droplet heads travel along `g_tangent` with elongated trailing
low-roughness wakes that momentarily collapse `roughness_wet` down to `~0.03`
and inject subtle micro-normal perturbations for crisp specular sparkle along
curved shoulders and the bust line.

### 4.3 Anatomical Pooling and Neckline Drip Continuity

`bevy-weather-core::wetness_ode` tracks explicit per-zone moisture reservoirs
integrated at fixed `dt` with strict `[0.0, 1.0]` clamping and zero `NaN`/`Inf`:

```text
rain_intake = rain_intensity * (1.0 - sky_occlusion) * exposed_area_factor

d(shoulder)/dt   = k_in * rain_intake - k_run_sh * shoulder - evap_film(shoulder)
d(upper_chest)/dt = k_in * rain_intake * face_guard + k_from_sh * shoulder
                    - k_pool * upper_chest - evap_film(upper_chest)
d(clavicle)/dt   = k_pool * upper_chest - k_spill_cl * clavicle - evap_film(clavicle)
d(cleavage)/dt   = k_spill_cl * clavicle - k_drip_neck * cleavage - evap_film(cleavage)
d(bodice)/dt     = k_drip_neck * cleavage + k_direct_cloth * rain_intake
                    - k_wick_down * bodice - evap_porous(bodice)
d(skirt_hem)/dt  = k_wick_down * bodice - evap_porous(skirt_hem)
```

Key physical invariants:

1. **Temporal phase lag**: upper chest wets first, clavicle/cleavage flux
   peaks next, and bodice wicking saturates last.
2. **Differential drying**: `evap_film > evap_porous`, so exposed skin dries
   faster than deeply wicked porous garment fabric.
3. **Shelter safety**: `sky_occlusion = 1.0` halts rain intake under roofs or
   umbrellas while keeping evaporation active.
4. **Anime face protection**: `face_exposure_mask` lets stylized projects keep
   the face soft while neck, collarbones, shoulders, and upper chest glisten.

### 4.4 Voronoi Puddle Ripples

`wet_ground_puddles.wesl` blends damp cobblestone darkening with height-masked
flat water puddles (`puddle_mask = smoothstep(h, h + eps, ground_puddle_wetness)`).
Multi-octave cell-hashed Voronoi centers emit time-expanding concentric ring
waves whose radial gradients perturb the flat puddle normal before evaluating
grazing Fresnel (`IOR = 1.333`) reflections of sky and warm lamps.

### 4.5 WebGL2 LDR Soft-Shoulder Clamp

When compiled with `@if(WEBGL2_LDR)`, all three WESL shaders finish with a
hue-preserving soft-shoulder tone clamp ensuring every output channel stays
strictly finite and `<= 1.0` without clipping specular highlights to flat white
or shifting crimson fabric hue toward orange/yellow.

---

## 5. Procedural 24 kHz Dynamic Weather Stereo Audio

Implemented in `crates/ef-audio-playback-bridge/src/weather_audio.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean, zero extra dependencies). Reuses
`constant_power_pan_gains` (`left^2 + right^2 == 1.0`), `soft_knee_limit`,
`encode_wav_pcm_s16le`, `parse_and_verify_wav_header`, and `fnv1a_bytes` from
`kinetic_sfx.rs` and `mixer.rs`.

| Synthesizer | Acoustic Model | Key Parameter Scaling | `REDUCED_MOTION` Behavior |
| --- | --- | --- | --- |
| `synthesize_rain_bed_pcm` | Decorrelated L/R high-passed white noise + mid-body warmth + 8-voice resonant upward-chirping droplet micro-transients | `rain_intensity` drives level and droplet probability; `fog_muffle` sweeps LP cutoff `9200 Hz -> 950 Hz` | Droplet micro-transients attenuated `-6.0 dB` with softer attack |
| `synthesize_wind_gust_pcm` | Dual decorrelated L/R gust LFOs sweeping low roar (`110..320 Hz`) and airy whistle (`280..1050 Hz`) filters | `wind_strength` scales energy and cutoff lift; `fog_muffle` caps whistle ceiling down to `420 Hz` | Gust LFO rate slowed to `0.55x`; peak gain trimmed `-3.0 dB` |
| `synthesize_thunder_pcm` | Initial sharp crack (distance-attenuated + air-absorption LP) transitioning into deep rolling stereo rumble with echo pockets | `ThunderAudioEvent::delay_s` validated against `distance_m / 343.0` (`+/- 0.05 s`); far strikes lose crack and darken | Crack attenuated `-9.0 dB` (`>= 6 dB` mandate), slower `22 ms` attack, LP capped at `1250 Hz`; rumble `-6.0 dB` with slower bloom |
| `synthesize_drip_foley_pcm` | Minnaert-inspired resonant upward-chirping ticks across `EaveStone`, `ArmorPlate`, and `NecklineCloth` | `rain_intensity` scales drip cadence; `fog_muffle` veils brightness; distinct harmonic mix per surface | Tick amplitude attenuated `-6.0 dB` with gentler attack |

Every render returns `RenderedWeatherAudio` with interleaved `pcm_f32`,
quantized `pcm_i16`, verified 44-byte RIFF/WAVE bytes (`24_000 Hz`, 2 ch, 16-bit),
64-bit FNV-1a digest, `peak_amplitude`, `left_rms`, `right_rms`,
`high_freq_rms` (first-difference spectral brightness proxy),
`clipped_samples == 0`, and `nan_or_inf_samples == 0`.

---

## 6. Formal Verification and Validation Matrix

| Layer | Crate | Verification Artifact | Target Gate |
| --- | --- | --- | --- |
| **ODE & Safety Proofs** | `bevy-weather-core` | 5 zero-escape `#[kani::proof]` harnesses (`0` `kani::assume`) | (1) Wetness ODE bounded `[0, 1]` and finite; (2) anatomical flux non-negativity & conservation (`upper_chest -> cleavage_channel -> bodice_wicking`); (3) `sky_occlusion` rain intake monotonicity; (4) `REDUCED_MOTION` lightning flash luminance delta cap; (5) `343.0 m/s` thunder delay monotonicity & finite bounds |
| **Shader ABI & Cross-Backend** | `bevy-wesl-wetness` | 10 `naga 30.0.2` permutations across 3 WESL shaders | WGSL + SPIR-V + MSL validation, byte-exact uniform reflection, unique digests, CPU reference parity (clearcoat lift, anime face suppression, gravity tangent rivulets, neckline drip handoff, Lagarde darkening, Voronoi ripples, WebGL2 LDR `<= 1.0`) |
| **Stereo Weather Audio** | `ef-audio-playback-bridge` | `tests/weather_audio_tests.rs` | Finite bounded PCM, verified 44-byte WAV header, `rain_intensity` monotonicity, `fog_muffle` HF rolloff, `343.0 m/s` validation, close vs distant thunder darkening, `>= 6 dB` `REDUCED_MOTION` crack softening, deterministic FNV-1a digests |
| **Planned Live GPU Proof** | `ef-gpu-offscreen` | Scene 13 (`dynamic_weather_wetness`) on RTX 4090 (`wgpu 30.0.2` Vulkan) | Dual HDR/LDR render verifying wet clearcoat lift over matte face, satin corset boning ribs, Voronoi puddle Fresnel reflections, slanted rain streaks, zero `NaN`/`Inf`, zero leaked arena allocations, following Scene 12 (`any_hair_marschner`) |

### 6.1 Offline Verification Commands

Run inside the repository Nix shell with `CARGO_BUILD_JOBS=2`:

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p ef-audio-playback-bridge -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-audio-playback-bridge --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-audio-playback-bridge
python3 scripts/check_wall.py
```
