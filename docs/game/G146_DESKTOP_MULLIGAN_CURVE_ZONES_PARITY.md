# G146 Desktop Mulligan Strip Wrap Fix, Deckbuilder Status & Active-Seat Zone Badges

## Scope

Desktop Bevy GUI polish strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe layouts:

1. **Mulligan Coach Probability Strip Single-Line Fix** (`src/ui.rs`):
   - Widened the Mulligan Coach card container from `max_width: 820px` to `max_width: 1180px`, switched `MulliganProbabilityStripMarker` to `FlexWrap::NoWrap` with `bevy::text::FontSize::Px(9.5)`, and added `bevy::text::TextLayout::no_wrap()` on `MulliganProbabilityReadoutMarker` so `Mull: 0)` never wraps onto a second line at `1440x900`.
2. **Deckbuilder Live Legality & Mana-Curve Quick-Status Line** (`src/ui.rs`):
   - Added `DeckbuilderQuickStatusStripMarker`, `DeckbuilderQuickStatusTextMarker`, and `format_deckbuilder_quick_status_line` reading directly from `session.deckbuilder.legality`, `session.deckbuilder.analytics`, and `g143.mana_curve_summary` (zero duplicated math).
3. **Tabletop Active Seat `LIB / GY / EX` Quick-Count Badges** (`src/ui.rs`):
   - Added `ActiveSeatZoneBadgesMarker` and `ActiveSeatZoneBadgeMarker` inside `BottomLeftDockMarker` (within the existing `240px` left-dock budget).

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `18.34s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g146_desktop_mulligan_curve_zones_qa --test g146_desktop_rule0_mulligan_qa --test g144_desktop_precon_vram_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests`: PASS (`15/15`: `g146_desktop_mulligan_curve_zones_qa` `3/3`, `g146_desktop_rule0_mulligan_qa` `2/2`, `g144_desktop_precon_vram_qa` `2/2`, `g94_responsive_hud_tests` `4/4`, `g96_arena_shell_parity_tests` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`4247 file(s) scanned, 0 violations`)
