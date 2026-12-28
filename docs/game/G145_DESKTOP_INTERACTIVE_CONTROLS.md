# G145 Desktop Interactive Controls Parity

## Scope

Interactive desktop controls added strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe, `FlexWrap::Wrap` + `flex_shrink: 0.0` + `Overflow::clip()` + `bevy::text::FontSize::Px(...)` layouts:

1. **Cosmetics Kinetic Theme Quick-Swatch Buttons** (`src/g73_suite.rs`):
   - Added `CosmeticsThemeSwatchBarMarker` and `CosmeticsThemeSwatchButtonMarker(KineticThemeStyle)` wired directly to `ArenaButtonAction::KineticSelectStyle` for `P5`, `Metaphor`, and `ZZZ`.
   - Extended `format_cosmetics_kinetic_theme_summary` with live WCAG relative-luminance contrast readout (`CR <ratio>:1`) alongside `#RRGGBB` hex tokens.
2. **Weather Preset Selector & Thunder Distance Stepper** (`src/g144_weather_hud_bridge.rs`, `src/g77_g78_ux.rs`, `src/ui.rs`):
   - Added `QUICK_WEATHER_PRESETS` (`Clear`, `Drizzle`, `Storm` / `Thunderstorm`), `THUNDER_DISTANCE_PRESETS_M` (`0m`, `343m`, `1029m`, `3430m`), `thunder_distance_m_to_delay_ms`, `G144WeatherHudState::preview_thunder_distance_m`, `set_preset`, and `set_preview_thunder_distance_m`.
   - Added `ArenaButtonAction::SetWeatherPreset` and `SetThunderDistanceMeters` wired to Audio Mixer buttons (`StemMixerWeatherControlsMarker`, `WeatherPresetButtonMarker`, `ThunderDistanceButtonMarker`), keeping live Mixer `343 m/s` / Woodworth ITD readout and Tabletop top-bar weather HUD synchronized.
3. **Tabletop Hover/Phase Quick-Help Tooltip Pill Toggle** (`src/desktop_hub.rs`, `src/ui.rs`):
   - Added `DesktopModeHubResource::tabletop_quick_help_open`, `ArenaButtonAction::ToggleTabletopQuickHelp`, `phase_quick_help_tip`, and footer toggle pill (`? Quick Help` / `Hide Help`).
   - Renders `TabletopQuickHelpTooltipMarker` as a sibling above `TabletopShortcutStripMarker` (leaving `BottomHudBarMarker` and `BottomRightDockMarker` contracts intact), showing the active phase tip and live `format_card_hover_summary_readout`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `15.96s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g145_desktop_interactive_controls_qa --test g144_desktop_audio_cosmetics_qa --test g144_desktop_deck_lobby_shortcuts_qa --test g144_desktop_weather_hud_qa --test g144_desktop_firewall_hover_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests`: PASS (`21/21`: `g145_desktop_interactive_controls_qa` `3/3`, `g144_desktop_audio_cosmetics_qa` `2/2`, `g144_desktop_deck_lobby_shortcuts_qa` `3/3`, `g144_desktop_firewall_hover_qa` `2/2`, `g144_desktop_weather_hud_qa` `3/3`, `g94_responsive_hud_tests` `4/4`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4150 file(s) scanned, 0 violations`)
