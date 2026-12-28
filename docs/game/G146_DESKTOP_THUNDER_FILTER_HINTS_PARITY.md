# G146 Desktop Thunder Readout, Deckbuilder Kind Filters & Mulligan Hint

## Scope

Desktop Bevy GUI polish strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe layouts:

1. **Settings/Perf HUD Live Thunder Delay Readout** (`src/desktop_hub.rs`):
   - Passed existing optional `g144_weather` into `spawn_perf_hud_panel` and added `format_settings_thunder_delay_readout`, `SettingsThunderDelayStripMarker`, and `SettingsThunderDelayTextMarker` delegating directly to `crate::g77_g78_ux::format_thunder_binaural_readout` (`343 m/s`, zero duplicated physics).
2. **Deckbuilder `Lands` / `Nonlands` Quick-Toggle Filter Chips** (`src/plugin.rs`, `src/ui.rs`):
   - Added `DeckbuilderQuickKindFilter` (`All` / `Lands` / `Nonlands`), `ArenaGuiSessionResource::deckbuilder_kind_filter`, `ArenaButtonAction::DeckbuilderToggleKindFilter`, and `DeckbuilderKindFilterChipMarker`.
   - Clicking an active chip toggles back to `All`, and `DeckbuilderInput::ResetFilters` clears it.
3. **Mulligan Modal Single-Line Shortcut Hint** (`src/ui.rs`):
   - Added `MULLIGAN_SHORTCUT_HINT` (`[K] Keep Hand | [M] Mulligan | [Esc] Close`) inside `MulliganShortcutHintMarker` with `FlexWrap::NoWrap` and `bevy::text::TextLayout::no_wrap()`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g146_desktop_thunder_filter_hints_qa --test g146_desktop_mulligan_curve_zones_qa --test g144_desktop_precon_vram_qa --test g96_arena_shell_parity_tests`: PASS (`12/12`: `g146_desktop_thunder_filter_hints_qa` `3/3`, `g146_desktop_mulligan_curve_zones_qa` `3/3`, `g144_desktop_precon_vram_qa` `2/2`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4283 file(s) scanned, 0 violations`)
