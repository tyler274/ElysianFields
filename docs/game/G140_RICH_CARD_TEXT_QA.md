# G140 Rich Card Text QA

Integration QA report for `crates/ef-rich-card-text`, implemented in
`crates/ef-rich-card-text/tests/g140_rich_card_text_qa_tests.rs`.

## Scope

1. **Mana-pip tokenization and WCAG AAA contrast**:
   - Exercises colored, colorless, generic (`{0}`, `{20}`), variable (`{X}`,
     `{Y}`, `{Z}`), hybrid, twobrid, Phyrexian, hybrid Phyrexian, `{T}`, `{Q}`,
     `{E}`, `{S}`, `{CHAOS}`, `{P}`, and `{A}` symbols across all
     `ColorblindPalette::ALL` entries.
   - Confirms canonical braced formatting, accessible labels, WCAG AAA contrast
     thresholds, secondary pip metadata on hybrid Phyrexian glyphs, and safe
     `SymbolKind::Unknown` fallback on invalid tokens.
2. **Reminder-text stripping, folding, and UTF-8 truncation bounds**:
   - Verifies `fold_reminder_text_bounded` strips reminders when disabled, keeps
     short reminders verbatim, truncates over-`MAX_REMINDER_BYTES` multi-byte
     UTF-8 strings cleanly on character boundaries with `"..."`, and handles caps
     below 3 bytes without panicking.
   - Verifies `wrap_oracle_text_bounded` tracks `folded_reminders` and
     `truncated_reminders` accurately.
3. **Bounded wrapping limits and dynamic box-fit determinism**:
   - Verifies `symbol_run_width_milli_px`, overflow-safe
     `can_fit_token_on_line` near `u32::MAX`, fail-closed `InvalidLineWidth` and
     `InvalidMaxLines` errors, `truncated_lines` and `single_token_overflow`
     flags, and splitting at `MAX_INLINE_SYMBOL_RUN`.
   - Verifies repeated `RichCardTypesetter::fit` calls yield identical layout
     geometry and `digest_hex`.
4. **Pure-ASCII fallback rendering**:
   - Verifies `sanitize_to_ascii`, `replace_inline_symbols_ascii`, loyalty,
     Saga, modal-bullet helpers, `render_rich_text_ascii`, and
     `render_laid_out_box_ascii` emit strictly pure ASCII on Unicode-heavy
     inputs including PUA codepoints.
