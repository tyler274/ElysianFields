# G144 Desktop Deckbuilder Archetypes, Lobby Readiness & Tabletop Shortcut Legend Parity

## Scope

Desktop Bevy GUI parity additions inside `crates/ef-arena-bevy-gui` matching Browser WASM `G144.60`, `G144.64`, and `G144.66` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe, `FlexWrap::Wrap` + `flex_shrink: 0.0` + `Overflow::clip()` layouts:

1. **Deckbuilder 3-Archetype Quick-Load Strip** (`crates/ef-arena-bevy-gui/src/ruleset_bridge.rs`, `src/plugin.rs`, `src/ui.rs`):
   - Added `DECKBUILDER_ARCHETYPE_PRESETS` (`midrange_ramp` / `Midrange Ramp`, `tempo_control` / `Tempo Control`, `rule0_showcase` / `Rule-0 Showcase`), each a 100-card offline Commander decklist using guaranteed offline catalog cards.
   - Added `ArenaButtonAction::LoadDeckArchetype(&'static str)` and `ArenaGuiSessionResource::active_deck_archetype`, updating `mtga_import_buffer`, active readout (`format_deck_archetype_readout`), and live pips/curve/legality analytics on click. `LoadStarterPrecon` clears `active_deck_archetype`.
   - Markers: `DeckArchetypeStripMarker`, `DeckArchetypeButtonMarker`, `DeckArchetypeReadoutMarker`.
2. **Lobby Offline Pod Readiness Strip** (`crates/ef-arena-bevy-gui/src/ui.rs`):
   - Added `LobbyReadinessStripMarker`, `LobbyReadinessBadgeMarker`, `LobbyReadinessReadoutMarker`, and `format_lobby_readiness_readout`.
   - Renders `[LOCAL POD READY]`, live `[CLOSED DECKLISTS]` / `[OPEN DECKLISTS]`, `[STARTERS SAFE]`, and a summary line showing ready/filled seats, human + AI counts, active format display name, decklist visibility, and active Rule-0 diff count.
3. **Tabletop Shortcut Legend Footer** (`crates/ef-arena-bevy-gui/src/ui.rs`):
   - Spawned `TabletopShortcutStripMarker` as a sibling immediately below `BottomHudBarMarker` (preserving `BottomHudBarMarker` and `BottomRightDockMarker` layout contracts verified by `g94_responsive_hud_tests` and `g96_arena_shell_parity_tests`).
   - Displays `TabletopActivePhaseBadgeMarker` (`Phase: <short_label>`) and `TabletopShortcutReadoutMarker` (`TABLETOP_SHORTCUT_LEGEND`) listing strictly actual bound desktop keys (`Space Pass | F2 Stack | F6 Turn | Ctrl Full Ctrl | F7 Modes | F8 Politics | F9 Replay | Esc Close`).

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `13.68s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_deck_lobby_shortcuts_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests --test g144_desktop_precon_vram_qa --test g144_desktop_lobby_rule0_qa`: PASS (`15/15`: `g144_desktop_deck_lobby_shortcuts_qa` `3/3`, `g144_desktop_lobby_rule0_qa` `2/2`, `g144_desktop_precon_vram_qa` `2/2`, `g94_responsive_hud_tests` `4/4`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4097 file(s) scanned, 0 violations`)
