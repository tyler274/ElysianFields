# G146 Desktop Lobby Rule-0 Banlist Presets & Mulligan Coach Probability Strip

## Scope

Desktop Bevy GUI parity additions strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe, `FlexWrap::Wrap` + `flex_shrink: 0.0` + `Overflow::clip()` + `bevy::text::FontSize::Px(...)` layouts:

1. **Lobby Rule-0 Banlist Preset Picker** (`src/ui.rs`):
   - Added `Rule0BanlistPreset` (`OfficialCommander`, `CasualNoFastMana`, `KitchenUnbanned`), `ArenaButtonAction::Rule0ApplyBanlistPreset`, `format_rule0_banlist_preset_readout`, and markers (`Rule0BanlistPresetBarMarker`, `Rule0BanlistPresetButtonMarker`, `Rule0BanlistPresetReadoutMarker`).
   - Updates `rule0_draft.disable_banlist`, `rule0_draft.house_banned_cards`, `rule0_draft.unbanned_cards`, and `rule0_draft_decklist_visibility`, refreshing the live Rule-0 diff banner immediately.
2. **Mulligan Coach Keep/Ship Probability Breakdown Strip** (`src/ui.rs`):
   - Added `format_mulligan_probability_breakdown` backed by `ef_mulligan_keep_coach::hypergeom_at_least_bps` on a 99-card / 37-land Commander baseline.
   - Displays keep score percentage + verdict, T3+ land probability, next-2-draw land probability, early curve flags (`T1/T2/T3`), ramp/interaction counts, and London Mulligan bottom count (`Bottom Now` / `Next Mull`).

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `0.69s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g146_desktop_rule0_mulligan_qa --test g144_desktop_lobby_rule0_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests`: PASS (`12/12`: `g146_desktop_rule0_mulligan_qa` `2/2`, `g144_desktop_lobby_rule0_qa` `2/2`, `g94_responsive_hud_tests` `4/4`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4151 file(s) scanned, 0 violations`)
