# G146 Desktop Lapidary Presets, Opponent Badges & Deckbuilder Legend

## Scope

Desktop Bevy GUI polish controls added strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe, `FlexWrap::Wrap` + `flex_shrink: 0.0` + `Overflow::clip()` + `bevy::text::FontSize::Px(...)` layouts:

1. **Lapidary Forge Cut/Mineral Quick-Preset Pills** (`src/desktop_hub.rs`, `src/ui.rs`):
   - Added `LapidaryQuickPreset`, `LAPIDARY_QUICK_PRESETS` (`Quartz Brilliant`, `Emerald Step`, `Corundum Intaglio` [ReverseCharacter, `950 um`], `Diamond Essex` [EssexCrystalMasterwork, `1800 um`]), `apply_lapidary_quick_preset`, and `ArenaButtonAction::ApplyLapidaryQuickPreset(usize)`.
   - Wired optional `lapidary_bench: Option<ResMut<'w, LapidaryBenchState>>` into existing `ArenaActionAuxParams` (zero new system parameters).
2. **Tabletop Opponent Seat Identity & Tax Badges** (`src/ui.rs`):
   - Added `OpponentIdentityTaxBadgeMarker(u8)` and `format_opponent_identity_tax_badge` emitting compact canonical WUBRG + command-tax tags (e.g., `[WU] Tax:+2`, `[BRG] Tax:+4`, `[C] Tax:+0`).
3. **Deckbuilder Legality & Foil Tier Legend Strip** (`src/ui.rs`):
   - Added `DeckbuilderLegendStripMarker` and `DeckbuilderLegendBadgeMarker` displaying `[LEGAL]`, `[BANNED]`, `[RULE-0]`, `[STARTERS SAFE]`, and `Foil: Standard / Prismatic / Flawless`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `6.46s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g146_desktop_lapidary_seat_badges_qa --test g144_desktop_autopass_lapidary_qa --test g144_desktop_deck_lobby_shortcuts_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests`: PASS (`16/16`: `g146_desktop_lapidary_seat_badges_qa` `3/3`, `g144_desktop_autopass_lapidary_qa` `2/2`, `g144_desktop_deck_lobby_shortcuts_qa` `3/3`, `g94_responsive_hud_tests` `4/4`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4152 file(s) scanned, 0 violations`)
