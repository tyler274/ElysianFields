# G141.14 Card Explainer & Mana-Font QA (`ef-rich-card-text`)

## Scope

Desktop Visual QA Pass #21 verification (test + doc only; zero `Cargo.toml` /
`Cargo.lock` or runtime edits) for `crates/ef-rich-card-text`.

## Verified Scenarios (`tests/g141_mana_font_colorblind_qa.rs`)

1. **Mana-font coverage & colorblind parity**:
   - `audit_mana_font_coverage()` is deterministic, reports `all_covered == true`
     with zero `missing_tokens`, valid PUA codepoints, non-empty CSS classes,
     pure-ASCII fallbacks, and accessible labels across all audited token
     categories (color, generic, variable, action, hybrid, twobrid, Phyrexian,
     hybrid Phyrexian, Saga chapters, DFC face markers).
   - `build_colorblind_parity_table(&ColorblindPalette::ALL)` emits 14 tokens
     per palette; every row meets `WCAG_AAA_MIN_CONTRAST_X100` with pure-ASCII
     badges/fallbacks and non-empty hex colors and accessible labels.

2. **Commercial fallback & CSS/XSS hardening**:
   - `FontDistributionProfile::Commercial` always resolves `ManaFontCss` and
     `ManaFontPua` requests to `SymbolRenderMode::InlineSvg`.
   - `generate_local_mana_font_css` neutralizes `javascript:`, remote
     `https://` / `//`, `data:`, `../`, CSS breakout quotes/braces, and CRLF
     `@import` payloads back to `/fonts`.
   - `render_rich_text_with_mode_and_palette` escapes `<script>` and quote
     attributes cleanly across oracle and reminder text while emitting
     `class="ef-mana-pip"` SVGs.

3. **Bounded wrapping & UTF-8-safe reminder folding**:
   - 60 consecutive `{W}` tokens split within `MAX_INLINE_SYMBOL_RUN` (`16`) and
     stay within `MAX_WRAP_LINES_CAP` (`32`).
   - Out-of-range line widths and line counts (`0`, `MAX_WRAP_LINES_CAP + 1`)
     fail closed with `WrapBoundsError`.
   - Multi-byte UTF-8 reminder text (em-dash, CJK, emoji) truncates strictly on
     valid UTF-8 char boundaries within `MAX_REMINDER_BYTES` (`240`).
   - `max_bytes < 3` and `show_reminders == false` fold cleanly.

4. **Nested keyword span bounds & cycle safety**:
   - `clamp_span_depth_cap(u8::MAX)` clamps to `MAX_KEYWORD_SPAN_DEPTH` (`3`).
   - `extract_nested_keyword_spans` enforces `MAX_KEYWORD_SPANS` (`32`), avoids
     infinite recursion on cyclic refs (`flying <-> reach`), and yields strictly
     ordered, char-boundary-aligned, in-bounds `depth == 0` byte ranges.

5. **Pure-ASCII zero-tofu fallback**:
   - `render_rich_text_ascii` and `sanitize_to_ascii` convert typographic
     dashes, bullets, quotes, section signs, arrows, math operators, Latin
     accents, zero-width codepoints, PUA glyphs, Saga/loyalty badges, and
     hybrid/Phyrexian tokens into guaranteed pure ASCII (`is_pure_ascii == true`).

## Observations

- `colorblind_and_keyword_spans.rs` still retains a local `local_fnv1a_64`
  helper (already tracked in `docs/game/G141_DRY_PHASE2_DEP_MATRIX.md`). Left
  untouched under test+doc scope.

## Verification

Offline gates executed via `nix develop --offline . --no-write-lock-file`:
- `cargo fmt -p ef-rich-card-text -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-rich-card-text --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-rich-card-text --lib --tests`
- `python3 scripts/check_wall.py`
