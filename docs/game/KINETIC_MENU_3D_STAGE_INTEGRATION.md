# Kinetic Menu 3D Stage Integration

## Overview

`crates/ef-arena-bevy-gui/src/kinetic_stage.rs` wires the clean-room
`bevy-kinetic-ui` choreography crate into the Bevy `0.20.1` Arena GUI client
via `KineticMenuStagePlugin`. The integration is headless-safe, `wasm32`-clean,
uses `#![forbid(unsafe_code)]`, and preserves existing live tabletop rendering
and decklist-visibility behavior unchanged.

## Screen-to-Camera Mapping

`MenuStageScreen` maps game screens bijectively onto
`bevy_kinetic_ui::MenuTabId`:

| `MenuStageScreen` | `MenuTabId` | Framing Intent |
| --- | --- | --- |
| `Home` | `Root` | Hero 3/4 shot framing the hovering crystal and 7-card fan |
| `Decks` | `Equipment` | Sweeping side orbit fanning the deck archetype stack |
| `PlayModes` | `Skills` | Low-angle Dutch tilt (`7.5 deg`, `30 deg` in `PainterlySerif`) |
| `Lapidary` | `Stats` | Tight macro close-up orbit centered on the gemstone pedestal |
| `Story` | `Codex` | Moody rim-lit profile depth shot |
| `Draft` | `Inventory` | Moody rim-lit profile depth shot angled opposite `Story` |
| `InMatch` | `Settings` | Crisp unobstructed tabletop framing (`backdrop_opacity = 0.0`) |

Automatic synchronization derives the target stage screen from
`(ArenaScreen, DesktopHubTab)` only when that tuple changes, so explicit UI or
test camera requests are never clobbered on subsequent ticks.

## Theme Presets and Accessibility

- `KineticStyleSelection` exposes user-toggleable theme switching across
  `PunkCutout`, `PainterlySerif`, and `StickerOrbit`.
- `ReducedMotion` switches `CameraChoreographer` to
  `MotionMode::ReducedMotion`, snapping camera shots, wipe progress, and rig
  motion cleanly in at most 1 tick and suppressing confirm inversion flashes.

## Pure-Data 3D Rig (`MenuStageRigSpec`)

Every frame evaluation (`MenuStageCameraState::step_frame` or the pure helper
`compute_stage_frame_state`) emits a deterministic `MenuStageFrameState`
containing:

- Hovering faceted `CenterpieceGemSpec` with `intaglio_preview_ready` enabled
  in `Lapidary` framing for future live `bevy-wesl-gemstone` previews.
- `7`-slot holographic `CardFanSlotSpec` arc (`CARD_FAN_COUNT = 7`).
- 3-point `StudioLightRig` (`Key`, `Fill`, `Rim`) tuned per screen and style.
- `24`-mote deterministic orbital ring (`STAR_MOTE_COUNT = 24`).
- `3` mode monoliths (`MODE_MONOLITH_COUNT = 3`) for `PlayModes`.
- Zero-obstruction match mode (`backdrop_opacity = 0.0`, scaled-down menu
  props, `tabletop_visible = true`).

## Audio-Visual Coupling

Distinct screen switches emit normalized `bevy_kinetic_ui::UiSfxEvent` cues
with clamped `pan` in `[-1.0, 1.0]` and `intensity` in `[0.0, 1.0]`. The
headless `sync_kinetic_menu_stage` system drains queued cues into Bevy
`Messages<UiSfxEvent>`.

## Verification

- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test kinetic_stage_tests`
- `python3 scripts/check_wall.py`
