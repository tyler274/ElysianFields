# Zero-Restart Live Settings and Profiled VRAM Budget Estimator

## Overview

`crates/ef-live-settings` provides a clean-room, pure-Rust, `#![forbid(unsafe_code)]`,
`wasm32`-clean contract for runtime configuration with **zero application restarts**:

- **`GameSettingsV1`** (`src/settings.rs`): schema-versioned settings across Display,
  Graphics, Audio, and UX/Accessibility (32 fields total), hot-reload classification
  (`requires_restart` -> `Vec<SettingChangePlan>` with `requires_app_restart == false`
  for 100% of fields), and atomic checksummed JSON persistence (`SettingsEnvelope` with
  FNV-1a 64-bit integrity verification).
- **VRAM Budget Meter & FPS Predictor** (`src/vram_estimator.rs`): segmented 9-bucket
  `VramBudgetBreakdown`, discrete/integrated headroom safety classification
  (`VramStatus::{Green, Yellow, Red}`), `FpsImpactEstimate` with bottleneck diagnosis
  (`Balanced`, `GpuBound`, `CpuBound`, `VramThrash`), per-setting hover delta tooltips,
  and the `recommend_settings` 60/120 FPS auto-tuner.
- **15-Second Display Revert Failsafe** (`src/revert_timer.rs`): `DisplayRevertGuard`
  state machine protecting risky display mode, resolution, and presentation-mode edits,
  rejecting negative/NaN/Inf delta times and preserving the original confirmed baseline
  across rapid chained edits.
- **Bounded Formal Proofs** (`src/kani_proofs.rs`): 5 zero-`kani::assume` proof harnesses
  verifying exact VRAM sum accounting, scale/texture monotonicity, status exhaustiveness
  and monotonicity, strict timeout revert behavior, and finite `[1.0, 500.0]` FPS bounds.

## UX Layout Contract

### 1. Segmented VRAM Budget Bar

Displayed persistently across the top header of the Settings overlay:

- Renders 9 color-coded horizontal segments matching `VramBudgetBreakdown`:
  1. `textures_mb`
  2. `render_targets_mb`
  3. `shadows_mb`
  4. `volumetric_fog_mb`
  5. `raytracing_bvh_mb`
  6. `hair_cloth_arenas_mb`
  7. `weather_particles_mb`
  8. `audio_buffers_mb`
  9. `ui_atlas_mb`
- Marker line at `available_budget_mb = total_vram_mb - os_reserved_mb`.
- Safety zone color:
  - **Green**: comfortable headroom (`>= 1024 MB` on discrete GPUs; `>= clamp(20%, 128 MB, 1024 MB)` on integrated/mobile/WebGPU).
  - **Yellow**: tight headroom approaching paging risk (`>= 256 MB` discrete; `>= clamp(8.3%, 64 MB, 256 MB)` integrated/mobile).
  - **Red**: critical pressure or overflow (`total_estimated_mb > available_budget_mb`), triggering a `VramThrash` warning banner.

### 2. Split-Screen Live Preview

Changing any Graphics, Audio, or UX control keeps the live game scene running behind
(or beside) the Settings sheet:

- A vertical split divider compares `previous` (left) vs `candidate` (right) in real time
  for shader, fog, wetness, hair LOD, upscaler, and post-FX changes.
- `ApplyMode::HotApply` mutations apply on the very next frame via uniforms/resources.
- `ApplyMode::SoftReconfigurePipeline` mutations rebuild render/audio pipeline state on
  a background/staging path and swap cleanly on a single frame boundary with no process
  restart.

### 3. Hover FPS Impact and Bottleneck Tooltips

Every setting row queries `estimate_fps(profile, candidate, reference)` and surfaces:

- Estimated FPS delta (`+X.X FPS` / `-X.X FPS`) and VRAM delta (`+N MB` / `-N MB`).
- Cost badge (`CostTier::{Low, Medium, High, Extreme}`).
- Bottleneck callout:
  - **`GpuBound`**: normal shading/RT bound; suggest upscaler or shadow/fog tuning.
  - **`CpuBound`**: explicit warning that lowering resolution or textures yields minimal
    gain; recommend lowering ray-traced acoustics, BVH tier, or volumetric hair simulation.
  - **`VramThrash`**: red overflow banner naming exact overage MB and highest-cost segments.

### 4. 15-Second Display Revert Failsafe

Edits to `display.width`, `display.height`, `display.window_mode`, or `display.present_mode`
set `needs_display_confirm == true` and arm `DisplayRevertGuard`:

1. `Idle` -> `PendingConfirmation { previous, candidate, remaining_s: 15.0 }`.
2. Modal displays live countdown (`Keep changes? Reverting in 14s...`) with `Keep` (`confirm`)
   and `Revert Now` (`cancel`).
3. Rapid chained changes keep the original confirmed `previous` baseline so the user can
   always recover to the last working display mode.
4. Negative, `NaN`, or `Inf` `dt_s` inputs return `RevertEvent::InvalidDeltaTime` without
   altering countdown state.
5. At `remaining_s <= 0.0`, state transitions atomically to `Reverted { restored: previous }`.

### 5. Recommended Auto-Tuner

The **Recommended** button runs `recommend_settings(profile, target_fps)`:

- Evaluates built-in presets in descending fidelity order:
  `Cinematic -> Ultra -> High -> Medium -> Low`.
- Disables hardware ray tracing on adapters with `has_hw_rt == false`.
- Tries `Dlss` (when HW RT is present) or `Fsr` (`Quality`, `Balanced`, `Performance`)
  before dropping to a lower preset.
- Selects the highest visual configuration that remains strictly in `VramStatus::Green`
  and meets `target_fps` (falling back to 720p `Low` on constrained integrated/mobile
  profiles).

## Bevy 0.20.1 Hot-Apply Mapping

| Setting Group | `ApplyMode` | Bevy 0.20.1 Integration Point |
| --- | --- | --- |
| `display.width` / `height` / `window_mode` / `present_mode` | `SoftReconfigurePipeline` | Mutate `Window` component (`resolution`, `mode`, `present_mode`) behind `DisplayRevertGuard` |
| `display.render_scale` / `graphics.upscaler*` | `SoftReconfigurePipeline` | Reconfigure camera render target extent and upscaling/reconstruction resource |
| `display.target_fps` | `HotApply` | Update frame-pacer deadline resource |
| `graphics.texture_quality` | `SoftReconfigurePipeline` | Adjust texture streaming mip bias and residency budget |
| `graphics.shadow_quality` | `SoftReconfigurePipeline` | Update `DirectionalLightShadowMap` / cascade config |
| `graphics.msaa` | `SoftReconfigurePipeline` | Update camera `Msaa` component (pipeline cache swap) |
| `graphics.ray_tracing_tier` | `SoftReconfigurePipeline` | Toggle hybrid / Solari path-tracing render graph node |
| `graphics.volumetric_fog` | `SoftReconfigurePipeline` | Update volumetric fog grid resolution resource |
| `graphics.weather_wetness_quality` | `HotApply` | Swap weather wetness uniform specialization |
| `graphics.hair_lod` | `SoftReconfigurePipeline` | Switch hair card vs volumetric strand simulation arena |
| `graphics.bloom` / `depth_of_field` / `motion_blur` | `HotApply` | Insert/update/remove camera post-FX components |
| `audio.listening_mode` / `raytraced_acoustics` | `SoftReconfigurePipeline` | Crossfade binaural vs stereo output graph; resize acoustic ray budget |
| `audio.*_db` | `HotApply` | Smoothly ramp mixer bus gain targets |
| `ux.*` | `HotApply` | Mutate kinetic menu preset, reduced-motion, Deaf/HoH visualizer, decklist default, and UI scale resources |

## Persistence Format

`GameSettingsV1::save_to_string()` emits a `SettingsEnvelope`:

```json
{
  "schema_version": 1,
  "fnv1a_64_hex": "0123456789abcdef",
  "payload_json": "{...}"
}
```

Hosts write to a sibling temp file, flush/sync, and atomically rename into place.
`GameSettingsV1::load_from_string()` fails closed on malformed JSON, schema mismatch,
FNV-1a checksum mismatch, non-finite numbers, or out-of-range fields.

## Optional `bevy-plugin` Integration (`LiveSettingsBevyPlugin`)

Enabling the optional `bevy-plugin` Cargo feature (`--features bevy-plugin`) compiles
`src/bevy_plugin.rs` against Bevy `0.20.1` (`features = ["std"]` only, zero extra
external crates, `wasm32-unknown-unknown`-clean, and headless-safe under
`MinimalPlugins`):

- **Ordered `LiveSettingsSystems`**:
  `HandleInput -> TickRevertTimer -> RecomputeVramEstimate -> ApplyLiveSettings`.
- **Messages (`bevy::ecs::message::Message`)**:
  - `SettingsCommandEvent`: `StagePreview`, `ApplyStaged`, `ApplyImmediate`,
    `ApplyPreset`, `RecommendForTargetFps`, `ConfirmDisplay`, `CancelDisplay`,
    `SelectTab`, `SetSplitCompareEnabled`, `SetSplitRatio`, `SetOverlayOpen`,
    `ResetDefaults`.
  - `SettingsChangedEvent`: emits newly active `GameSettingsV1`, per-field
    `SettingChangePlan` list (`requires_app_restart == false`), `reverted`/`confirmed`
    flags, and live `VramBudgetBreakdown` + `FpsImpactEstimate`.
- **Split-Screen UI View Model (`SplitScreenSettingsUiModel`)**:
  - Left viewport metadata (`active_settings` vs `preview_settings`, clamped
    `split_ratio` in `[0.15, 0.85]`).
  - Right 7-tab panel (`Graphics`, `Display`, `Audio`, `Weather`, `Accessibility`,
    `Keybinds`, `HUD`).
  - Persistent 9-segment `VramBarView`, bottleneck badge (`Balanced`, `GPU Bound`,
    `CPU Bound`, `VRAM Thrash`), warning banner, per-setting hover delta tooltips, and
    15-second `RevertBannerView`.

Verification results are recorded on the swarm delivery log after running offline
`fmt`, `clippy` (with and without `bevy-plugin`), `wasm32` check (with and without
`bevy-plugin`), `cargo test --features bevy-plugin`, and `scripts/check_wall.py`.
