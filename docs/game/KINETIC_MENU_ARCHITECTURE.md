# Kinetic Menu Architecture (`crates/bevy-kinetic-ui`)

`crates/bevy-kinetic-ui` is a standalone, upstreamable (`MIT OR Apache-2.0`),
`#![forbid(unsafe_code)]`, `wasm32`-clean Bevy `0.20.1` crate implementing
high-craft kinetic menu choreography, analytical harmonic springs, state-driven
3D camera transitions, audio-visual SFX events, and three `naga 30.0.2`-validated
WESL `UiMaterial` shaders.

The crate itself is strictly clean-room and franchise-neutral. It encodes three
distinct visual/motion archetypes extracted from high-craft console menu design:

- **`PunkCutout`**: Sharp comic silhouette collage, tilted display typography,
  diagonal hard splits, offset drop-backings, and 1-frame confirm inversion
  flashes.
- **`PainterlySerif`**: Diorama Dutch-angle root framing, ragged brushstroke
  sweep highlights, side-profile depth stacks, and bone-white serif contrast
  over deep burgundy/charcoal with chartreuse/crimson accents.
- **`StickerOrbit`**: State-driven 3D camera orbits, skewed parallelogram tab
  pills, matte obsidian cards with acid-lime active pills, and calibrated
  underdamped spring overshoot (`5-8%`).

## 1. Four-Layer Compositing Z-Stack

All three themes share a deterministic 4-layer screen-space Z-stack:

| Z Layer | Name | Backing Asset / System | Role |
| --- | --- | --- | --- |
| 0 | Backdrop + Giant Ghost Text | `halftone_ghost_backdrop.wesl` (`HalftoneGhostBackdropMaterial`) | Repeating angled halftone dot/starburst comic grid plus low-opacity diagonal ghost watermark silhouettes |
| 1 | Live 3D Stage / Gem / Character | `CameraChoreographer` + Bevy `Camera3d` | Live 3D focal subject framed off-center (up to `+0.55` right) with state-driven orbit yaw, pitch, Dutch roll, and FOV |
| 2 | Skewed / Brushstroke Foreground UI | `skewed_trapezoid_panel.wesl` (`SkewedTrapezoidPanelMaterial`) | Sheared trapezoid/parallelogram cards, ragged brushstroke edge masks, crisp offset drop-backings, and active sweep highlights |
| 3 | Diagonal Wipe & Confirm Flash | `kinetic_wipe_transition.wesl` (`KineticWipeTransitionMaterial`) | Full-screen diagonal shard/brushstroke transition wipe (`progress` `0..1`, `angle_rad`) and optional 1-frame invert flash |

## 2. Quantitative Style Presets & Timing Budgets

| Parameter | `PunkCutout` | `PainterlySerif` | `StickerOrbit` |
| --- | --- | --- | --- |
| Diagonal split / wipe angle | `21.5 deg` (`18..=25`) | `28.0 deg` | `18.0 deg` |
| Panel skew angle | `-9.0 deg` (`-12..=-6`) | `-7.5 deg` | `-16.5 deg` |
| Tab pill skew angle | `-9.0 deg` | `-8.0 deg` | `-16.5 deg` (`-18..=-15`) |
| Title tilt angle | `-11.0 deg` (`-14..=-8`) | `-3.5 deg` | `-6.0 deg` |
| Root pause Dutch roll | `-4.0 deg` | `30.0 deg` (`25..=35`) | `0.0 deg` |
| Skill shot low-angle Dutch roll | `6.0 deg` | `12.0 deg` | `7.5 deg` (`5..=10`) |
| Subject X screen anchor | `0.35` | `0.55` (right `55%`) | `0.22` |
| Equipment orbit yaw | `120.0 deg` | `130.0 deg` | `142.5 deg` (`135..=150`) |
| Wipe duration budget | `150 ms` (`120..=180`) | `210 ms` | `175 ms` |
| Brush sweep duration budget | `140 ms` | `210 ms` (`180..=240`) | `165 ms` |
| Orbit settle duration budget | `170 ms` | `240 ms` | `290 ms` (`260..=320`) |
| Target overshoot ratio | `0.0%` (critical) | `1.5%` | `6.5%` (`5..=8%`) |
| Confirm flash duration | `1` frame | `0` frames | `0` frames |

All primary transitions complete inside the `120-320 ms` responsiveness envelope
so navigation never blocks player input.

## 3. Analytical Harmonic Spring Solver (`src/spring.rs`)

Menu camera axes and UI element offsets use a closed-form unit-mass harmonic
oscillator (`x'' + 2 * zeta * omega_n * x' + omega_n^2 * (x - target) = 0`)
supporting all three damping regimes:

- **Underdamped (`0 <= zeta < 1`)**: Exact damped sinusoid with analytical
  position and velocity updates.
- **Critically damped (`zeta == 1`)**: Exact exponential decay without ringing.
- **Overdamped (`zeta > 1`)**: Exact dual real-root exponential solution.

Because the solution is analytical rather than semi-implicit Euler, arbitrary
frame deltas (including hitch recovery or headless fixed-step ticks) remain
unconditionally stable and exact.

Calibration formulas:

- `overshoot_ratio(zeta) = exp(-pi * zeta / sqrt(1 - zeta^2))`
- `damping_ratio_from_overshoot(M_p) = -ln(M_p) / sqrt(pi^2 + ln(M_p)^2)`
- `settle_time_ms(omega_n, zeta) = 4000 / (zeta * omega_n)` (2% settling bound)

For `StickerOrbit` (`M_p = 0.065`, `settle_ms = 290.0`):
`zeta ~= 0.6564`, `omega_n ~= 21.01 rad/s`.

Normalized easing helpers (`exp_ease_out`, `cubic_bezier_eval` with bounded
Newton-Raphson + bisection fallback, and `shortest_angle_delta_deg`) complement
spring motion for wipes and origin-dependent whip curves.

## 4. State-Dependent Camera Choreography (`src/camera.rs`)

`MenuPoseTransitionTable` indexes transitions by `(MenuTabId, MenuTabId)` rather
than only the destination tab. Navigating to `Equipment` from `Root`, `Stats`,
or `Skills` yields distinct:

- Interpolation curves (`UnderdampedSpring` vs `CubicBezier` vs `ExpEaseOut`)
- Wipe slant angles and durations
- Stereo SFX pan and intensity
- Confirm inversion flash triggers

Default camera shots cover all seven tabs:

- `Root`: Framing anchor matching the active preset's hero pose.
- `Stats`: Medium 3/4 front shot (`yaw 32 deg`, `pitch 5 deg`, `dist 3.0`).
- `Skills`: Push-in low-angle Dutch shot (`yaw -18 deg`, `pitch -8.5 deg`,
  `roll 5..10 deg`, `dist 2.25`, `fov 34 deg`).
- `Equipment`: Rear/side spring-overshoot orbit (`yaw 135..150 deg` in
  `StickerOrbit`, `pitch 8 deg`, `dist 2.65`).
- `Inventory`, `Codex`, `Settings`: Distinct spatial anchors for broad reading
  and low-distraction controls.

## 5. Audio-Visual Coupling (`src/events.rs`)

`CameraChoreographer` emits `UiSfxEvent` messages (`HoverTick`, `TabWhip`,
`ConfirmSlash`, `BackCancel`, `FlashInvert`) carrying:

- `pan`: Stereo pan clamped strictly to `[-1.0, 1.0]` (derived from yaw sweep
  direction or screen anchor delta).
- `intensity`: Normalized amplitude clamped strictly to `[0.0, 1.0]`.
- Non-finite inputs sanitize safely to `0.0`.

The headless-safe `advance_camera_choreography` system drains queued events into
Bevy's `Messages<UiSfxEvent>` channel each update tick.

## 6. WESL Shader Suite & Uniform ABI (`assets/shaders/`, `src/uniforms.rs`)

Each shader compiles through `ef_shader_lab` and validates via `naga 30.0.2`
across WGSL, SPIR-V, and MSL with zero errors (12 total `@if(...)` permutations):

| Shader | Feature Flags | Permutations | Uniform Struct | Byte Size |
| --- | --- | --- | --- | --- |
| `skewed_trapezoid_panel.wesl` | `BRUSH_EDGE`, `REDUCED_MOTION` | `4` | `SkewedPanelUniforms` | `112 B` |
| `kinetic_wipe_transition.wesl` | `BRUSH_SHARD`, `REDUCED_MOTION` | `4` | `KineticWipeUniforms` | `64 B` |
| `halftone_ghost_backdrop.wesl` | `STARBURST_GRID`, `REDUCED_MOTION` | `4` | `HalftoneBackdropUniforms` | `80 B` |

All three `UiMaterial` implementations bind their packed 16-byte-aligned uniform
block at `@group(1) @binding(0)` to match Bevy `0.20.1` `bevy_ui_render`
conventions (leaving `@group(0)` for View/Globals uniforms).

## 7. `REDUCED_MOTION` Accessibility Contract

When `MotionMode::ReducedMotion` is enabled:

1. `SpringScalar::set_target` / `step` and `SpringVec3::set_target` / `step`
   snap instantaneously to `target` with zero velocity.
2. `CameraChoreographer::request_transition` snaps directly to the destination
   `CameraShot`, sets `wipe_progress = 1.0`, and suppresses `flash_frames_remaining`
   and `FlashInvert` audio transients.
3. `skewed_trapezoid_panel.wesl` removes shimmer oscillation under
   `@if(REDUCED_MOTION)`.
4. `kinetic_wipe_transition.wesl` collapses sweep travel into a short centered
   cut/fade under `@if(REDUCED_MOTION)`.
5. `halftone_ghost_backdrop.wesl` scales drift speed by
   `REDUCED_MOTION_SPEED_SCALE` (`0.35`) under `@if(REDUCED_MOTION)`.

## 8. Integration Plan for `ef-arena-bevy-gui`

### Phase `[G104.2]` -- Theme & Motion Plumbing
1. Add `bevy-kinetic-ui` dependency behind `ef-arena-bevy-gui`'s UI shell
   feature set (desktop + wasm32).
2. Register `BevyKineticUiPlugin` in the client app builder, mapping the user's
   accessibility setting to `MotionMode::ReducedMotion` / `MotionMode::Standard`.
3. Map top-level Arena navigation screens (Play, Decks, Collection, Story,
   Settings) to `MenuTabId` and trigger `CameraChoreographer::request_transition`
   on tab change.
4. Forward `UiSfxEvent` messages into `ef-audio-director` /
   `ef-tabletop-audio-haptics` using `pan` and `intensity` for spatial cues.

### Phase `[G104.3]` -- Layered UI Material Rollout
1. Mount `HalftoneGhostBackdropMaterial` behind the live 3D tabletop/gem/avatar
   viewport (Z-layer 0) and bind giant translucent title watermarks.
2. Sync the active `Camera3d` transform/FOV from `CameraChoreographer::current_shot()`
   when inside shell/deck/collection views (Z-layer 1), keeping gameplay camera
   authority untouched during live matches.
3. Replace flat tab pills and card drawers with `SkewedTrapezoidPanelMaterial`
   (Z-layer 2), exposing runtime style switching across `PunkCutout`,
   `PainterlySerif`, and `StickerOrbit`.
4. Overlay `KineticWipeTransitionMaterial` (Z-layer 3) driven directly by
   `wipe_progress`, `active_wipe_angle_deg()`, and `flash_intensity()`.
