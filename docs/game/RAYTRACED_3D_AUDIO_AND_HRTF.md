# Ray-Traced 3D Audio, Binaural HRTF, and Accessibility Architecture

## Overview

This document specifies the clean-room, pure-Rust, `wasm32`-clean spatial audio stack
running on Bevy `0.20.1`:

- `crates/bevy-raytraced-audio`: dynamic median-split `AcousticBvh`, 3-band
  (`250 Hz / 1 kHz / 4 kHz`) energy-conserving material presets, cone occlusion and
  permeation, corner/portal edge diffraction, multi-bounce early reflections (`<= 4`
  bounces, `<= 16` taps), Sabine/Eyring room RT60 estimation, skybox `outdoor_factor`,
  radial Doppler pitch shift, ISO-inspired atmospheric absorption, and surface-hit
  pulses.
- `crates/bevy-binaural-dsp`: headphone-first Woodworth spherical-head ITD, head-shadow
  ILD, elevation pinna notch HRTF, `<= 16` directional binaural early-reflection taps,
  unitary Hadamard FDN-8 dynamic room reverb, loudspeaker constant-power fallback, and
  soft-knee output limiting.
- `crates/ef-raytraced-audio-bevy`: headless-safe Bevy `0.20.1` ECS plugin uniting
  `bevy-raytraced-audio`, `bevy-binaural-dsp`, `bevy-weather-core`, and
  `ef-audio-playback-bridge`.

Every crate enforces `#![forbid(unsafe_code)]`, avoids platform-specific native
libraries so `wasm32-unknown-unknown` builds remain clean, and runs without a GPU or
audio device under Bevy `MinimalPlugins`.

## Coordinate Convention Bridge

The two pure-Rust DSP/acoustics crates intentionally use independent listener-local
polarity conventions:

| Crate | Right | Up | Forward |
| --- | --- | --- | --- |
| `bevy-raytraced-audio` (`ListenerPose::local_direction`) | `+X` | `+Y` | `+Z` |
| `bevy-binaural-dsp` (`SpatialDspParams::direction_local`) | `+X` | `+Y` | `-Z` |

`ef_raytraced_audio_bevy::raytracer_dir_to_binaural_dir` translates every direct arrival
vector and every early-reflection tap direction from `[x, y, z]` to normalized
`[x, y, -z]`. Degenerate zero-length or non-finite vectors fall back safely to
`[0.0, 0.0, -1.0]`.

## Plugin Architecture (`RaytracedAudioPlugin`)

Systems execute in a strictly ordered chain during `Update` under
`RaytracedAudioSystems`:

1. `SyncAcousticMeshes`: creates procedural slab or box-room BVH groups for newly
   spawned `AcousticMeshTag` entities, applies dynamic translation deltas, toggles
   `enabled` flags for opening/closing doors, and flushes pending BVH refit/rebuild.
2. `TraceAcoustics`: resolves the active `SpatialListener` pose and all
   `SpatialAudioEmitter` poses, calls `AcousticRaytracer::trace_frame`, converts each
   `EmitterAcousticResult` into `SpatialDspParams`, and caches room metrics.
3. `CoupleWeather`: bridges `bevy_weather_core::WeatherDirector` (`rain_intensity`,
   `wind_vec`, `fog_density`, `snow_intensity`, `ash_intensity`) with
   `RoomAcoustics::outdoor_factor` and updates outdoor weather emitters.
4. `TickThunderQueue`: ticks in-flight lightning acoustic wavefronts in
   `PendingThunderQueue`, emits `ThunderCrackReadyEvent` messages on arrival, and
   ingests newly fired `bevy_weather_core::ThunderEvent` messages for the next delay
   cycle.
5. `UpdateVisualizers`: decays `AcousticPulseBuffer` entries, pushes new
   `AcousticSurfaceHit` pulses tagged with emitter occlusion, and refreshes normalized
   `HudCompassArc` directional indicators.

`RaytracedAudioPlugin` checks whether `Messages<ThunderEvent>` is already registered so
applications may add `WeatherCorePlugin` either before or after `RaytracedAudioPlugin`
without conflicts.

## Headphone Binaural HRTF (ITD / ILD / Pinna)

When `SpatialListener::listening_mode` is `ListeningMode::HeadphonesBinaural`:

- **Interaural Time Difference (ITD)**: modeled using the spherical-head Woodworth
  formula (`DEFAULT_HEAD_RADIUS_M = 0.0875 m`, `SPEED_OF_SOUND_M_S = 343.0 m/s`), giving
  realistic sub-millisecond arrival precedence for the nearer ear.
- **Interaural Level Difference (ILD)**: frequency-dependent head-shadow low-shelf/low-pass
  attenuation scales smoothly with lateral incidence angle.
- **Pinna Elevation Cues**: spectral notch filtering tracks vertical elevation so
  overhead weather and elevated emitters separate cleanly from horizon sources.
- **Early Reflections and FDN-8 Late Tail**: up to 16 ray-traced early taps carry their
  own ITD/ILD and spectral tilt before feeding the Hadamard FDN-8 late reverb driven by
  live `rt60_s`, `room_volume_m3`, and `outdoor_factor`.
- **Loudspeaker Fallback**: `ListeningMode::SpeakersStereo` switches to constant-power
  panning without interaural comb coloration.

## Speed-of-Sound Lightning-to-Thunder Scheduling (`343.0 m/s`)

Visual lightning flashes always trigger immediately at strike time while sound travels
at `SPEED_OF_SOUND_MPS = 343.0 m/s`:

- `dist = (bolt_nearest_pos - listener_pos).length()`
- `delay_s = dist / 343.0`
- Representative arrivals:
  - `85.0 m` -> `~0.248 s`
  - `343.0 m` -> `~1.000 s`
  - `686.0 m` -> `~2.000 s`

`PendingThunderQueue` exposes:

- `schedule_thunder_from_bolt_world_pos(bolt_nearest_pos, listener_pos, intensity, reduced_motion)`
- `schedule_thunder_from_bolt_oriented(...)`
- `enqueue_weather_thunder_event(...)` (automatically invoked when
  `bevy_weather_core::ThunderEvent` arrives, using `nearest_point_on_bolt` when matching
  bolt geometry is active)

Each ready `ThunderCrackReadyEvent` carries a binaurally-positioned `SpatialDspParams`,
a validated `ef_audio_playback_bridge::ThunderAudioEvent`, and the propagated
`reduced_motion` transient-softening flag.

## Indoor / Outdoor Weather Rain-Muffling Coupling

`WeatherAudioCouplingState` combines `WeatherDirector::current` with
`RoomAcoustics::outdoor_factor` (`1.0` = open sky, `0.0` = fully enclosed). Because a
listener standing on open flat ground sees sky across the upper hemisphere and terrain
across the lower hemisphere (`outdoor_factor ~= 0.50`), sky exposure is normalized as
`sky_open = (outdoor_factor / 0.45).clamp(0.0, 1.0)` so open-ground weather stays
bright while enclosed roofs muffle overhead rain cleanly:

- **Low-pass Cutoff Crossfade**: log-frequency interpolation between open-air rain
  (`18_000 Hz` clear down to `4_500 Hz` in saturated fog) and roof-muffled indoor rain
  (`750 Hz` clear down to `320 Hz` in saturated fog).
- **Level Attenuation**: outdoor rain scales smoothly from `1.0` outdoors down to
  `0.28` indoors; wind scales from `1.0` down to `0.20`.
- **Room Reverb Preservation**: ray-traced 3-band `rt60_s` and `room_volume_m3` flow
  directly into `SpatialDspParams` so enclosed stone rooms naturally lengthen decay.
- **Audio Synthesis Bridge**: `WeatherAudioCouplingState::to_weather_audio_params` and
  `synthesize_coupled_rain_pcm` feed directly into `ef-audio-playback-bridge` so
  procedural 24 kHz stereo rain beds mirror live enclosure muffling and `reduced_motion`.

## Deaf / Hard-of-Hearing Acoustic Accessibility

Two first-class ECS resources expose real-time spatial sound information for visual
rendering without relying on stereo hearing:

- **`AcousticPulseBuffer`**: records world-space `AcousticSurfaceHit` contact points,
  normals, spectral RGB color hints (`low` = warm rumble, `mid` = voice, `high` = crisp
  transient), and `occluded` flags. Pulses decay quadratically over `pulse_lifetime_s`
  and prune automatically below `pulse_min_intensity`.
- **`HudCompassArc`**: emits intensity-sorted `CompassIndicator` records containing
  horizontal `bearing_rad` (`[-PI, PI]`), vertical `elevation_rad` (`[-PI/2, PI/2]`),
  normalized `arc_x` (`[-1.0, 1.0]`), `occluded` / `occlusion_factor`, `band_color_hint`,
  and transient `is_thunder` markers.

## Verification Summary

All checks run offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo metadata --offline --locked --format-version 1 > /dev/null`: PASS
- `cargo fmt -p ef-raytraced-audio-bevy -- --check`: PASS
- `cargo clippy --offline -j 2 -p ef-raytraced-audio-bevy --all-targets -- -D warnings`: PASS (0 warnings, 1.59s)
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-raytraced-audio-bevy`: PASS (2.14s)
- `cargo test --offline -j 2 -p ef-raytraced-audio-bevy -- --nocapture`: PASS (6 passed, 0 failed, 0 ignored; 0 unit, 6 integration, 0 doc-tests; 0.03s)
- `python3 scripts/check_wall.py`: PASS (2308 file(s) scanned, 0 violations)

Integration tests covered:
- Walking listener from open ground outdoors into an enclosed stone room (`outdoor_factor ~ 0.0`), verifying lower rain cutoff, softer gain, longer mid RT60, and darker `ef-audio-playback-bridge` synthesized rain bed.
- Opening and closing a dynamic stone door (`AcousticMeshTag::enabled`) updates occlusion and `muffle_cutoff_hz` on the next tick.
- Exact 3D lightning-to-thunder delays at `343.0 m` (`~1.0 s`), `686.0 m` (`~2.0 s`), and `85.0 m` (`~0.25 s`) with immediate visual flash tracking.
- End-to-end `bevy_weather_core::ThunderEvent` ingestion into `PendingThunderQueue` emitting `ThunderCrackReadyEvent` with propagated `reduced_motion` and validated `ThunderAudioEvent`.
- `BinauralSpatialProcessor` rendering finite, non-clipping headphone stereo PCM with right-ear energy dominance and Woodworth ITD arrival precedence for a `+X` source.
- Deaf/HoH `AcousticPulseBuffer` decay/eviction, `HudCompassArc` bearing/occlusion tagging, and `+Z` -> `-Z` coordinate conversion invariants.
