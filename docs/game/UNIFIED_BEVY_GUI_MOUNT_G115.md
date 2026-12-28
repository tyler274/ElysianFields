# Unified Bevy 0.20.1 GUI Mount (G115)

## Overview

`crates/ef-arena-bevy-gui/src/g115_unified_mount.rs` (`#![forbid(unsafe_code)]`,
`wasm32`-clean with default features) converges the G110-G119 subsystems directly
inside `ArenaBevyGuiPlugin` via the idempotent `G115UnifiedMountPlugin`.

## Mounted Bevy Plugins

Every plugin registration is guarded with `if !app.is_plugin_added::<...>()` so
`G115UnifiedMountPlugin` can be mounted standalone or through `ArenaBevyGuiPlugin`
without resource, message, or plugin duplication:

| Plugin | Crate | Responsibility |
| --- | --- | --- |
| `LiveSettingsBevyPlugin` | `ef-live-settings` (`bevy-plugin`) | Zero-restart 7-tab settings, 9-segment VRAM bar, 15s display revert banner |
| `LapidaryBevyUiPlugin` | `ef-lapidary-bevy-ui` | Gem/intaglio forge, Extraction Satchel HUD, opt-in Ante wager modal |
| `WeatherCorePlugin` | `bevy-weather-core` (`bevy-plugin`) | 8 dynamic weather presets, lightning flash envelopes, `343.0 m/s` `ThunderEvent` |
| `RaytracedAudioPlugin` | `ef-raytraced-audio-bevy` | Indoor/outdoor rain muffling, `PendingThunderQueue`, Deaf/HoH `AcousticPulseBuffer` and `HudCompassArc` |

## Cross-Subsystem HUD and State Adapters (`G115UnifiedGuiState`)

- **Auto-pass & lobby privacy** (`ef-commander-lobby`): 4-seat APNAP
  `PriorityPassResolver` and host-only `LobbyAdminPrivacyConfig`
  (`HostValidationOnly` default).
- **Card anatomy & nested mechanics explainer** (`ef-arena-ux`): `CardRenderSpec`
  with Mana Font glyph strip, dynamic oracle text-fit, and bounded explainer stack.
- **Offline persona banter** (`ef-voice-emote-director`): `OfflinePersonaFallbackBackend`
  with chapter-indexed fail-closed Spoiler Firewall and Commercial narrator fallback.
- **Deckbuilder lapidary slotter & starter lock** (`ef-arena-deckbuilder-ui`):
  `LapidaryPickerView` and `StarterDeckLockBadge`.
- **Mobile touch controls** (`ef-mobile-touch-shell`): `ExplainerDrawerController` and
  `ArenaAutoPassToggleState` synced with seat 0 auto-pass policy.

## Live Coupling Chain (`G115UnifiedSystems`)

1. `SyncLiveSettings`: propagates `LiveSettingsRes::active.ux.reduced_motion` into
   `LightningSystemState::motion_mode` and `audio.listening_mode` into every
   `SpatialListener` component.
2. `SyncThunderToBanter`: consumes `ThunderCrackReadyEvent` from
   `RaytracedAudioPlugin`, tracks active `WeatherPreset`, and emits offline
   spoiler-safe persona banter reactions.
3. `SyncMobileTouchAndHud`: advances unified sync tick telemetry.

## Verification

Offline verification commands (run inside `nix develop` with `CARGO_BUILD_JOBS=2`):

- `cargo metadata --offline --locked --no-deps --format-version 1 > /dev/null`
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test g115_unified_mount_tests -- --nocapture`
- `python3 scripts/check_wall.py`
