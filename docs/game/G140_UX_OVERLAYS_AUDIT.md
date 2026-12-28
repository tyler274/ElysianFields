# G140 Audit: `ef-arena-bevy-gui::ux_overlays`

## Scope
Audited `crates/ef-arena-bevy-gui/src/ux_overlays.rs` (2,348 lines) on `feat/g140-ux-overlays-audit` (off `fb93f376`) for state transitions, bounds/overflow/UTF-8 slicing safety, `B0004` UI hierarchy hygiene, and pure-ASCII compliance. Zero `Cargo.toml`/`Cargo.lock` or rules edits.

## Findings and Fixes
1. **UTF-8 slice panic in `parse_hex_color`**:
   - Previously checked only `clean.len() == 6` before slicing `&clean[0..2]`, `&clean[2..4]`, `&clean[4..6]`. A 6-byte UTF-8 string containing multibyte characters would panic with a non-char-boundary slice.
   - Fixed by guarding with `clean.is_ascii()`.
2. **Incomplete Saga chapter parsing in `parse_saga_chapter_count`**:
   - Previously stopped after the first Roman numeral on comma-chained chapter lines (e.g. `"I, II, III - ..."`) and did not recognize em-dash (`U+2014`) or en-dash (`U+2013`) separators.
   - Fixed using escaped `\u{2014}` / `\u{2013}` checks (keeping source 100% pure ASCII) and iterating comma-chained chapter numerals to track the true maximum chapter (`1..=6`).
3. **`u8::MAX` seat display overflow**:
   - Replaced `seat + 1` with `u16::from(seat) + 1` across `local_seat`, `s.seat`, `top.controller_seat`, `item.controller_seat`, `taken_by_seat`, and `drawer.target_seat` formatting paths so malformed `u8::MAX` values cannot panic in debug builds.

## Regression Tests
Added `crates/ef-arena-bevy-gui/tests/g140_ux_overlays_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering Saga chapter parsing, `saga_lore_count` / `resolve_planeswalker_loyalty` bounds, keyword gloss pure-ASCII checks, stack toggle symmetry, and `B0004` hierarchy check.
