# G144 Desktop Weather Gem & HUD Integration

Pure-ASCII summary of the live desktop weather cycle pill, atmosphere readout,
reduced-motion flash gate, and optional 3D tabletop gem sync wired inside
`crates/ef-arena-bevy-gui`.

## Architecture

- **Bridge module**: `crates/ef-arena-bevy-gui/src/g144_weather_hud_bridge.rs`
  - Resource: `G144WeatherHudState`
  - System set: `G144WeatherHudSystems::SyncWeatherHud` (ordered `.after(arena_sync_screen_state)` and `.before(arena_sync_ui_tree)`)
  - Plugin: `G144WeatherHudBridgePlugin` (mounted inside `ArenaBevyGuiPlugin`)
  - Helpers: `next_weather_preset`, `format_weather_hud_readout`, `sanitize_unit_f32`
- **Live sources** (all optional at the system level so standalone headless apps stay safe):
  - `bevy_weather_core::WeatherDirector` (8 presets: `Clear`, `Overcast`, `Drizzle`, `Downpour`, `Thunderstorm`, `DenseFog`, `Blizzard`, `AshStorm`)
  - `bevy_weather_core::LightningSystemState` (`last_flash.normalized_intensity`)
  - `ef_raytraced_audio_bevy::PendingThunderQueue` (soonest finite positive `remaining_s`, rounded to ms and clamped to `0..=60_000`)
  - `ReducedMotion` and `G115UnifiedGuiState::last_reduced_motion`
- **3D tabletop gem sink**:
  - Under `#[cfg(feature = "native-window")]`, `sync_g144_weather_hud_system` updates `Option<ResMut<ef_bevy_table_3d::TabletopWeatherGemState>>` with `rain_intensity`, `storm_wetness`, `thunder_delay_ms`, `lightning_flash`, and `reduced_motion`.
- **Reduced-motion invariant**:
  - Whenever reduced motion is enabled, `lightning_flash` is forced strictly to `0.0` on both `G144WeatherHudState` and `TabletopWeatherGemState`.

## Tabletop Top HUD Bar Control

- Added `ArenaButtonAction::CycleWeather`, `WeatherCycleButtonMarker`, and `WeatherHudReadoutMarker` in `crates/ef-arena-bevy-gui/src/ui.rs` (re-exported from `src/lib.rs`).
- Placed inside `TopToolbarMarker` with `flex_shrink: 1.0`, `min_width: Val::Px(0.0)`, `max_width: Val::Px(195.0)`, and `Overflow::clip()` to prevent clipping or zero-size layout issues at `1280px` width.
- Displays a compact pure-ASCII label formatted as `Wx: <Preset> | Thunder: <ms>ms` (default: `Wx: Clear | Thunder: 0ms`).
- `arena_sync_ui_tree` tracks `G144WeatherHudState::snapshot_digest` inside a combined `Local<(Option<u64>, Option<u64>)>` tuple alongside `G143AnalyticsHoverState::snapshot_digest` so external `WeatherDirector` / thunder changes rebuild the readout immediately without exceeding Bevy's 16-parameter system limit.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_weather_hud_qa --test g143_gui_analytics_hover_qa --test g142_kinetic_menu_settings_ux_qa --test g115_unified_mount_tests`: PASS (`16/16`: `g144_desktop_weather_hud_qa` `3/3`, `g143_gui_analytics_hover_qa` `6/6`, `g142_kinetic_menu_settings_ux_qa` `4/4`, `g115_unified_mount_tests` `3/3`)
- `native_window_tabletop_weather_gem_state_syncs_live` is gated under `#[cfg(feature = "native-window")]` and was not executed in the default headless test profile.
- `python3 scripts/check_wall.py`: PASS (`3858 file(s) scanned, 0 violations`)
