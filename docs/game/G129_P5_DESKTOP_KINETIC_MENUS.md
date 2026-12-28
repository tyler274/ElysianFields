# G129 Persona 5 `PunkCutout` Kinetic Desktop Menus

## Overview

Upgrades `crates/ef-arena-bevy-gui` (`kinetic_foreground.rs`, `ui.rs`, `lib.rs`)
so Main Menu renders high-contrast **Persona 5 `PunkCutout`** kinetic chrome
while preserving zero-restart switching across all three `bevy_kinetic_ui`
presets (`PunkCutout`, `PainterlySerif`, `StickerOrbit`) and `ReducedMotion`
snapping with zero `Cargo.toml` or `Cargo.lock` edits.

## Highlights

- **Palette helper (`p5_menu_palette`)**: bold crimson (`#E60023`), obsidian
  (`#0D0D12`), ivory (`#F7F3EA`), and brushed gold (`#D4AF37`) for `PunkCutout`;
  live zero-restart switch to `PainterlySerif` and `StickerOrbit`.
- **Halftone/starburst accent strip (`spawn_kinetic_starburst_strip`)**:
  multi-segment angled divider below the hero banner with explicit non-zero
  pixel heights (`0` zero-size nodes).
- **Slanted `-6 deg` callout rail (`spawn_kinetic_callout_rail`)**: layered
  spring-animated cutout cards wired to real `ArenaButtonAction` handlers for:
  1. `COMMANDER` (`PlaySoloVsBots`)
  2. `DECKBUILDER` (`OpenDeckbuilder`)
  3. `LOBBY & RULE-0` (`OpenLobbyBrowser`)
  4. `LAPIDARY FORGE` (`HubOpenTab(DeckVaultAndGoldfish)`)
  5. `STORY & ROGUELIKE` (`HubOpenTab(RoguelikeAndBetrayal)`)
  6. `LIVE SETTINGS` (`HubOpenTab(PerfHud)`)
  7. `DOWNLOADS` (`HubOpenTab(ExpansionPacks)`)
- **Reduced-motion safety**: snaps `-6 deg` callout tilt to `0.0 deg` and
  suppresses confirm flash invert immediately.
- **Compatibility**: retains `KineticForegroundState::default()` so existing
  `kinetic_foreground_tests` remain intact.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -p ef-arena-bevy-gui --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-arena-bevy-gui --offline --locked -j 2`
- `cargo test -p ef-arena-bevy-gui --offline --locked -j 2 --test g129_p5_kinetic_menus_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
