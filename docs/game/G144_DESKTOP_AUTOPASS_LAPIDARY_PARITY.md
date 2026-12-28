# G144 Desktop Auto-Pass Toggle & Lapidary Optics Parity

Pure-ASCII summary of the live `TopToolbarMarker` Auto-Pass toggle sync and
Desktop Lapidary Gem Optics readout (`RI / Disp / Cut / Relief`) in
`crates/ef-arena-bevy-gui`.

## Live Interactive Auto-Pass Toggle

- Re-exported `AutoPassHudBadgeMarker` alongside grouped `SystemParam` structs
  `ArenaActionAuxParams` and `ArenaUiBridgeParams` (keeping both
  `arena_handle_button_interactions` and `arena_sync_ui_tree` comfortably under
  Bevy's 16-parameter system limit).
- Fixed a state-sync gap in `ArenaButtonAction::G73ToggleAutoPass`: toggling
  now updates both `ArenaFullSuiteResource::seat_prefs` and
  `G126LiveSettingsAutopassState::flags.autopass_enabled` (re-evaluating seats
  and refreshing the snapshot digest), keeping the `Auto-Pass: ON` /
  `Auto-Pass: OFF` / `Full Control / Manual` toolbar pill consistent across both
  subsystems.

## Desktop Lapidary Gem Optics Readout (`RI / Disp / Cut / Relief`)

- Added `format_lapidary_optics_readout`, `LapidaryOpticsReadoutStripMarker`,
  and `LapidaryOpticsReadoutTextMarker` in
  `crates/ef-arena-bevy-gui/src/desktop_hub.rs` (re-exported from `src/lib.rs`).
- Reads live `ef_lapidary_bevy_ui::LapidaryBenchState` (with safe finite checks
  and relief mapping `0` / `950` / `1800` um matching Browser WASM parity).
- Rendered inside `spawn_story_panel` with `FlexWrap::Wrap`, `Overflow::clip()`,
  pure-ASCII labels, and `Node`-backed `B0004`-safe subtree.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_autopass_lapidary_qa --test g144_desktop_precon_vram_qa --test g144_desktop_weather_hud_qa --test g143_gui_analytics_hover_qa`: PASS (`13/13`: `g144_desktop_autopass_lapidary_qa` `2/2`, `g144_desktop_precon_vram_qa` `2/2`, `g144_desktop_weather_hud_qa` `3/3`, `g143_gui_analytics_hover_qa` `6/6`)
- `python3 scripts/check_wall.py`: PASS (`3918 file(s) scanned, 0 violations`)
