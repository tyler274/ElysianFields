# G144 Desktop Audio Thunder/ITD & Cosmetics Theme Summary Parity

Pure-ASCII summary of the Desktop Audio Mixer thunder distance + Woodworth
binaural ITD readout (`G144.21` parity) and Desktop Cosmetics Kinetic Theme
summary pill (`P5 / Metaphor / ZZZ` hex readout) in `crates/ef-arena-bevy-gui`.

## Audio Mixer: Thunder Distance & Woodworth Binaural ITD

- Added `StemMixerThunderItdStripMarker`, `StemMixerThunderItdReadoutMarker`,
  `WOODWORTH_DEFAULT_HEAD_RADIUS_M` (`0.0875`), `WOODWORTH_MAX_HEAD_RADIUS_M`
  (`0.15`), `THUNDER_MAX_DISTANCE_M` (`3_430.0`),
  `compute_thunder_woodworth_itd_ms`, and `format_thunder_binaural_readout` in
  `crates/ef-arena-bevy-gui/src/g77_g78_ux.rs` (re-exported from `src/lib.rs`).
- Uses `bevy_weather_core::SPEED_OF_SOUND_MPS` (`343.0`) and the canonical
  Woodworth spherical-head formula matching `bevy-binaural-dsp`.
- Syncs live from `G144WeatherHudState::thunder_delay_ms` inside
  `spawn_stem_mixer_panel`, rendering pure-ASCII
  `Dist: <m> m | Delay: <ms> ms @ 343 m/s | ITD: L +<ms> ms / R +<ms> ms`
  (`FlexWrap::Wrap`, `flex_shrink: 0.0`, `Overflow::clip()`, `B0004`-safe).

## Cosmetics & Playmats: Kinetic Theme Summary Pill

- Added `CosmeticsThemeSummaryPillMarker`, `CosmeticsThemeSummaryTextMarker`,
  and `format_cosmetics_kinetic_theme_summary` in
  `crates/ef-arena-bevy-gui/src/g73_suite.rs` (re-exported from `src/lib.rs`).
- Reads live RGB palette colors straight from
  `crate::kinetic_foreground::p5_menu_palette(fg.style)` (`P5 (PunkCutout)`,
  `Metaphor (PainterlySerif)`, `ZZZ (StickerOrbit)`), formatting exact `#RRGGBB`
  `Accent` / `Backdrop` / `Ink` hex tokens with zero hardcoded drift.
- Rendered inside `spawn_cosmetics_playmats_panel` (`FlexWrap::Wrap`,
  `flex_shrink: 0.0`, `Overflow::clip()`, pure ASCII, `B0004`-safe).
- **SystemParam safety**: zero new system parameters added to
  `arena_sync_ui_tree` or `arena_handle_button_interactions`.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_audio_cosmetics_qa --test g144_desktop_firewall_hover_qa --test g144_desktop_weather_hud_qa --test g142_kinetic_menu_settings_ux_qa`: PASS (`11/11`: `g144_desktop_audio_cosmetics_qa` `2/2`, `g144_desktop_firewall_hover_qa` `2/2`, `g144_desktop_weather_hud_qa` `3/3`, `g142_kinetic_menu_settings_ux_qa` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4007 file(s) scanned, 0 violations`)
