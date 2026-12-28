# Mana Font Coverage, Colorblind Badges & Nested Keyword Spans

This document specifies the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
coverage audit, colorblind parity table, and bounded nested keyword link span
builder added in `crates/ef-rich-card-text/src/colorblind_and_keyword_spans.rs`.

## 1. Mana Font Coverage Audit

`audit_mana_font_coverage()` verifies PUA validity, `mana-font` CSS classes,
pure-ASCII fallbacks, and accessible labels across:

- Colored & colorless mana: `{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}`
- Generic & variable mana: `{0}`, `{1}`, `{2}`, `{10}`, `{20}`, `{X}`, `{Y}`, `{Z}`
- Actions & counters: `{T}`, `{Q}`, `{S}`, `{E}`
- All 10 hybrid pairs (`{W/U}` .. `{G/U}`), all 5 twobrids (`{2/W}` .. `{2/G}`),
  all 5 Phyrexians (`{W/P}` .. `{G/P}`), and hybrid-Phyrexians (`{G/W/P}`, `{B/G/P}`)
- Saga chapter emblems (`SAGA_1`, `SAGA_2`, `SAGA_3`)
- DFC front/back markers (`DFC_FRONT`, `DFC_BACK`)

Results carry a deterministic 64-bit FNV-1a digest.

## 2. High-Contrast Colorblind Symbol Badges & ASCII Parity

`build_colorblind_parity_table(palettes)` projects core symbols across every
`ColorblindPalette` variant, exposing foreground/background hex values, single
letter badges, WCAG AAA contrast compliance (`>= WCAG_AAA_MIN_CONTRAST_X100`),
and exact pure-ASCII fallbacks.

## 3. Bounded Nested Inline Keyword Link Spans

`extract_nested_keyword_spans(text, max_depth, max_spans)` performs:

- Longest-match whole-word scanning for `depth == 0` inline spans with strictly
  ordered non-overlapping UTF-8 byte ranges.
- Cycle-safe BFS popover expansion (for example `flying <-> reach`,
  `double_strike -> first_strike`, `ward -> hexproof`, `trample -> deathtouch`,
  `initiative -> monarch`, `partner -> commander_tax`).
- Strict hard caps: `MAX_KEYWORD_SPAN_DEPTH = 3`, `MAX_KEYWORD_SPANS = 32`.

## 4. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `colorblind_and_keyword_spans.rs`:

1. `verify_nested_keyword_span_depth_capped`: proves depth caps never exceed
   `MAX_KEYWORD_SPAN_DEPTH` and emitted depths stay strictly `< cap`.
2. `verify_span_byte_ranges_ordered_and_in_bounds`: proves clamped span pairs
   stay strictly ordered, non-overlapping, and inside `0..=text_len`.

## 5. Offline Verification Commands

```bash
cargo fmt -p ef-rich-card-text -- --check
cargo clippy --offline -j 2 -p ef-rich-card-text --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-rich-card-text
cargo test --offline -j 2 -p ef-rich-card-text
python3 scripts/check_wall.py
```
