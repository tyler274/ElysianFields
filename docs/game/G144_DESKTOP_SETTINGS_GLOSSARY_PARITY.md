# G144 Desktop Settings Diagnostic Reset & Glossary Category Filter

Pure-ASCII summary of the Desktop Settings Zero-Restart Diagnostic / Reset
Defaults strip (`G144.56` parity) and canonical `MechanicCategory` Glossary
Filter (`QA-W27-02` parity) in `crates/ef-arena-bevy-gui`.

## Settings Zero-Restart Diagnostic & Reset Defaults

- Added `SettingsDiagnosticStripMarker`, `SettingsDiagnosticTextMarker`,
  `SettingsResetDefaultsButtonMarker`, and
  `ArenaButtonAction::HubResetSettingsDefaults` (`src/desktop_hub.rs`,
  `src/ui.rs`, `src/lib.rs`).
- Displays:
  `Zero-Restart Hot-Reload: ACTIVE | VRAM Tiers: 2G..24G (10% OS Reserve) | Cloud Calls: 0`.
- Clicking `Reset Defaults` resets `ColorblindPalette::Normal`,
  `reduced_motion = false`, and `KineticStyleSelection::default()` across
  `hub`, `reduced_motion`, `kinetic_style`, `kinetic_fg`, `kinetic_stage`, and
  `odds_persona` with zero restarts and zero new Bevy system parameters.

## Glossary Canonical Category Filter (`MechanicCategory::ALL`)

- Added `DesktopModeHubResource::glossary_category`,
  `GlossaryCategoryStripMarker`, `GlossaryCategoryButtonMarker`,
  `GlossaryCategoryReadoutMarker`, `glossary_category_short_label`,
  `glossary_category_counts`, and
  `ArenaButtonAction::HubGlossarySetCategory`.
- Partitions all offline mechanics cleanly across `All`, `Evergreen`,
  `Core Rules`, `Commander`, and `HSR`, displaying live
  `Showing X / Y Mechanics | Category: <label>` (`FlexWrap::Wrap`,
  `flex_shrink: 0.0`, `Overflow::clip()`, pure ASCII, `B0004`-safe).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_settings_glossary_qa --test g144_desktop_profile_onboarding_chat_qa --test g144_desktop_precon_vram_qa --test g142_kinetic_menu_settings_ux_qa`: PASS (`11/11`: `g144_desktop_settings_glossary_qa` `2/2`, `g144_desktop_profile_onboarding_chat_qa` `3/3`, `g144_desktop_precon_vram_qa` `2/2`, `g142_kinetic_menu_settings_ux_qa` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4056 file(s) scanned, 0 violations`)
