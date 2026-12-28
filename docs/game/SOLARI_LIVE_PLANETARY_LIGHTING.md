# Solari Live Planetary Lighting (`DAB-1854`)

This document describes how the six G95.4 planetary Solari lighting presets in
`crates/ef-solari-lighting/src/planetary_presets.rs` are wired into
`EfSolariLivePlugin` (`crates/ef-solari-lighting/src/live.rs`) behind the
`--features solari-live` Cargo feature.

## Overview

`EfSolariLivePlugin` bridges policy contracts and planetary lighting presets
onto Bevy `0.20.1` (`bevy_light` + optional `bevy_solari`) while remaining
safe in headless CI builds that do not mount a `RenderApp`.

Key types exported under `#[cfg(feature = "solari-live")]`:

- `ActivePlanetarySolariPreset` (`Resource`): holds the active
  `PlanetaryDestination`, validated `DestinationSolariPreset` snapshot,
  `reduced_motion_locked` flag, deterministic 64-bit FNV-1a `preset_digest`,
  and monotonic `switch_count`.
- `SwitchPlanetarySolariPreset` (`Message`): Bevy `0.20.1` message requesting a
  live switch to any `PlanetaryDestination`, with optional
  `reduced_motion_locked` calm-lock enforcement.
- `SolariLiveConfig` (`Resource`): runtime configuration resource carrying
  ReSTIR/bounce/sample settings, `force_pbr_fallback`, derived linear key and
  ambient colors, `ambient_brightness`, `exposure_ev`, `contrast`,
  `max_bloom_intensity`, and `max_strobe_hz`. Constructed via
  `SolariLiveConfig::from_policy(...)` or
  `SolariLiveConfig::from_planetary_preset(preset, force_pbr_fallback)`.
- `build_directional_light_from_preset(&DestinationSolariPreset)`: reuses
  `destination_preset_to_bevy_lights` for illuminance/shadow flags and applies
  the preset's linear RGB key tint.
- `build_global_ambient_light_from_preset(&DestinationSolariPreset)`: derives
  a balanced linear RGB tint (35% key + 65% rim) and contrast-scaled ambient
  brightness clamped to `[80.0, 600.0]`.
- `apply_planetary_solari_preset_system`: Bevy `Update` system registered in
  `EfSolariLivePlugin::build` before any fallback early return.

## Planetary Destinations

All six destinations from `PlanetaryDestination::ALL` are supported:

| Destination | Preset ID | Album Code | Hosiery Sheen Mode |
| --- | --- | --- | --- |
| `HertaSpaceStation` | `herta_space_station` | `hss` | `sheer_and_fishnet_any_hit` |
| `BelobogEternalFreeze` | `belobog_eternal_freeze` | `jvi` | `alpha_masked_sheer` |
| `XianzhouLuofu` | `xianzhou_luofu` | `xlu` | `sheer_and_fishnet_any_hit` |
| `PenaconyDreamscape` | `penacony_dreamscape` | `pnc` | `sheer_and_fishnet_any_hit` |
| `AmphoreusDawn` | `amphoreus_dawn` | `amp` | `alpha_masked_sheer` |
| `AstralExpressCosmos` | `astral_express_cosmos` | `cos` | `sheer_and_fishnet_any_hit` |

## Preset Switching Flow

1. A caller emits `SwitchPlanetarySolariPreset::new(dest)` or
   `SwitchPlanetarySolariPreset::with_reduced_motion(dest, true)` using a
   Bevy `MessageWriter` or `world.write_message(...)`.
2. During `Update`, `apply_planetary_solari_preset_system` consumes queued
   messages and applies the last queued request (deterministic last-write-wins
   within a frame).
3. If `reduced_motion_locked` is `true`, `apply_reduced_motion_calm_lock`
   zeroes `ambient_pulse_hz`, `env_rotation_deg_per_sec`, and `max_strobe_hz`,
   clamps `contrast` to `max_contrast_calm`, caps `max_bloom_intensity` at
   `0.15`, and forces `restir = false`.
4. The system updates every `DirectionalLight` entity (`color`, `illuminance`,
   `shadow_maps_enabled`, `contact_shadows_enabled`), updates
   `GlobalAmbientLight` (`color`, `brightness`) if present, refreshes
   `SolariLiveConfig` while preserving `force_pbr_fallback`, and writes the
   new `ActivePlanetarySolariPreset` snapshot and incremented `switch_count`.

## Hardware Solari and PBR Fallback Behavior

- `EfSolariLivePlugin::build` always initializes `ActivePlanetarySolariPreset`,
  `SolariLiveConfig`, `SolariCapabilityReport`, `GlobalAmbientLight` (if not
  already present), `SwitchPlanetarySolariPreset`, and
  `apply_planetary_solari_preset_system`.
- Only when `force_pbr_fallback == false` and `RenderApp` is present does the
  plugin register upstream `SolariPlugins`.
- `EfSolariLivePlugin::finish` inspects `RenderDevice::features()` against
  `SolariPlugins::required_wgpu_features()` via `inspect_solari_wgpu_support`:
  - `SolariFallbackMode::HardwareSolari`: all required ray-query features are
    present and `force_pbr_fallback == false`.
  - `SolariFallbackMode::DeferredPbrFallback`: missing `RenderDevice`, missing
    `WgpuFeatures`, or `force_pbr_fallback == true`.
- Preset switching runs identically in both modes so lighting snapshots stay
  consistent between hardware ray tracing and fallback PBR rendering.

## Live RTX 4090 `--solari` QA Recipe

Build and launch the desktop client with the live Solari feature enabled on a
Vulkan RTX 4090 host (keeping `CARGO_BUILD_JOBS=2` to protect RAM):

```sh
CARGO_BUILD_JOBS=2 cargo run --offline -j 2 -p ef-game-app \
  --features "native-window,solari-live" \
  -- --gui --solari --desktop-visual-qa-dir /tmp/ef-solari-qa
```

Recommended verification checks on the captured frames:

1. Confirm `SolariCapabilityReport::fallback_mode` reports `HardwareSolari`
   with an empty `missing_wgpu_features` list.
2. Switch across all six `PlanetaryDestination::ALL` arenas and confirm key
   direction tint, ambient fill, and shadow contrast match each destination's
   preset values without exposure clipping or bloom blowout.
3. Repeat each destination with `reduced_motion_locked: true` and verify zero
   ambient pulse/strobe modulation and calm contrast/bloom bounds.
4. Re-run with `force_pbr_fallback: true` (or without `--solari`) and confirm
   `DeferredPbrFallback` applies the same `DirectionalLight` and
   `GlobalAmbientLight` updates cleanly with no panics.

## Headless Verification Commands

```sh
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c \
  cargo fmt -p ef-solari-lighting -- --check
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c \
  cargo clippy --offline -j 2 -p ef-solari-lighting --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c \
  cargo clippy --offline -j 2 -p ef-solari-lighting --features solari-live --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c \
  cargo test --offline -j 2 -p ef-solari-lighting
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c \
  cargo test --offline -j 2 -p ef-solari-lighting --features solari-live
```
