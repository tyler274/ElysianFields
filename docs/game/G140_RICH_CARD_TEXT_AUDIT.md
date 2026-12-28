# G140.509 `ef-rich-card-text` Audit Report

- **Branch**: `feat/g140-rich-card-text-audit` (base `3c117ffe` / `feat/g63-unified-desktop-web`)
- **Crate**: `crates/ef-rich-card-text` (`#![forbid(unsafe_code)]`, 9 source modules)
- **Scope**: `crates/ef-rich-card-text/src/`, `crates/ef-rich-card-text/tests/g140_rich_card_text_audit_tests.rs`, `docs/game/G140_RICH_CARD_TEXT_AUDIT.md`

## Findings & Fixes

1. **CSS/URL injection and traversal bypass in `sanitize_local_font_base_url`** (`src/mana_font.rs`)
   - `sanitize_local_font_base_url` previously blocked only `://`, leading `//`, `data:`, and `cdn.`, allowing single quotes, parentheses, semicolons, backslashes, newlines, or `..` segments to break out of CSS `url('{base}/mana.woff2')`.
   - Restricted `font_base_url` to an allowlist of ASCII alphanumeric, `/`, `-`, `_`, and `.` characters and rejected any `..` path segment, normalizing invalid inputs to `"/fonts"`.
2. **Loyalty badge sentinel collision in `try_parse_loyalty_prefix`** (`src/tokenizer.rs`)
   - Numeric parsing accepted `[-32768]` and `[+32767]`, colliding with `LOYALTY_MINUS_X` (`i16::MIN`) and `LOYALTY_PLUS_X` (`i16::MAX`).
   - Rejected numeric loyalty values equal to either sentinel. Switched `find_matching_paren` nesting increment to `saturating_add(1)`.
3. **Overflow-safe layout measurement and bounded wrap casts** (`src/layout.rs`, `src/mana_symbol_and_reminder_wrap_bounds.rs`)
   - Replaced raw `u64` multiplications/sums and `as u32` truncations in `layout_at_font_size`, `measure_symbol_milli_px`, `measure_reminder_milli_px`, and `measure_text_milli_px` with `saturating_mul`/`saturating_add` and `u32::try_from(...).unwrap_or(u32::MAX)`.
   - Replaced `depth += 1` with `depth.saturating_add(1)` and `as u16`/`as u32` casts with `try_from(...).unwrap_or(...)` in `mana_symbol_and_reminder_wrap_bounds.rs`.
4. **Pure-ASCII source cleanup across `src/`** (`src/ascii_fallback.rs`, `src/layout.rs`, `src/lib.rs`, `src/tokenizer.rs`)
   - Replaced non-ASCII glyphs in doc/line comments with ASCII equivalents and escaped all runtime Unicode literals (`\u{2014}`, `\u{2013}`, `\u{2022}`, `\u{2212}`). All 9 `src/*.rs` modules are now 100% pure ASCII with bit-identical runtime strings and layout digests.
5. **Regression tests added** (`tests/g140_rich_card_text_audit_tests.rs`)
   - `local_mana_font_css_blocks_css_breakout_traversal_and_remote_urls`: verifies CSS breakout, traversal, backslash, newline, and remote URL payloads normalize to `"/fonts"` while valid local paths remain preserved.
   - `loyalty_prefix_rejects_sentinel_collisions_and_preserves_unicode_tokens`: verifies `[-32768]`/`[+32767]` rejection plus exact handling of `[-X]`, Unicode minus, Saga chapters, and modal bullets.
   - `layout_measurement_saturates_at_extreme_font_sizes_without_overflow`: verifies saturation at `u32::MAX` font sizes without overflow or panic.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs` and submodules; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero production `.unwrap()`/`.expect()`/`panic!` across all 9 `src/*.rs` modules.
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (`colorblind_and_keyword_spans.rs` and `mana_symbol_and_reminder_wrap_bounds.rs`; zero proof assumption escapes).
- Zero `Cargo.toml`/`Cargo.lock` edits, zero spoiler tokens, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-rich-card-text -- --check`: PASS
- `cargo clippy -j 2 -p ef-rich-card-text --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-rich-card-text --lib --tests --offline --locked`: PASS (`65/65`: `0` unit, `5` `ascii_fallback_tests`, `3` `colorblind_and_keyword_spans_tests`, `3` `g140_rich_card_text_audit_tests`, `4` `g140_rich_card_text_qa_tests`, `15` `mana_font_tests`, `3` `mana_symbol_and_reminder_wrap_bounds_tests`, `32` `rich_card_text_tests`)
- `python3 scripts/check_wall.py`: PASS (`3454` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
