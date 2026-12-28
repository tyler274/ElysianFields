# G142.7 Section 6 UI and Card-Text Seam QA

Verification and regression coverage for `docs/game/G141_DRY_PHASE2_DEP_MATRIX.md`
Section 6 across `ef-rich-card-text`, `ef-card-renderer-core`, and
`ef-ui-catalog` (`#![forbid(unsafe_code)]`, zero `Cargo.toml` / `Cargo.lock`
edits, zero runtime edits).

## Added Regression Suites

1. `crates/ef-rich-card-text/tests/g142_sec6_rich_text_qa.rs` (3 tests):
   - Verifies `PUA_UNKNOWN_FALLBACK` is in the Unicode PUA, checks all 8
     `(SymbolRenderMode, FontDistributionProfile)` combinations for
     `resolve_effective_symbol_mode` and `is_mana_font_allowed`, and confirms
     `audit_mana_font_coverage` has zero missing tokens.
   - Verifies `build_colorblind_parity_table` determinism across all
     `ColorblindPalette::ALL` modes and asserts pairwise distinct
     `letter_badge`, `ascii_fallback`, and `accessible_label` values across
     `{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}` with WCAG AAA contrast.
   - Verifies exact `MAX_REMINDER_BYTES` (`240`) vs `241` byte truncation
     boundary, hidden reminder accounting (`folded_reminders == 1`), nested
     balanced parentheses, and unclosed `{` / `(` termination safety.
2. `crates/ef-card-renderer-core/tests/g142_sec6_card_frame_qa.rs` (2 tests):
   - Verifies `estimate_oracle_capacity_chars_pure` is strictly monotonic across
     every step from `ORACLE_FONT_MAX_TENTHS_PT` (`110`) down to
     `ORACLE_FONT_MIN_TENTHS_PT` (`65`) by `ORACLE_FONT_STEP_TENTHS_PT` (`5`),
     and confirms `select_oracle_font_tenths_pt_pure` flags overflow cleanly.
   - Verifies pairwise disjointness and symmetric `rects_overlap_pure` on all 5
     canonical slots (`title`, `art`, `typeline`, `oracle`, `pt_box`), plus
     `SlotOutOfBounds` rejection across all 5 slots in both
     `validate_frame_boxes_non_overlapping` and `compute_frame_layout_report`.
3. `crates/ef-ui-catalog/tests/g142_sec6_ui_catalog_qa.rs` (3 tests):
   - Verifies `verify_theme_wcag_aa` passes all 13 semantic pairs in both
     `ThemeMode::Light` and `ThemeMode::Dark`, `verify_contrast_pairs` and
     `validate_wcag_aa_contrast_pure` fail closed on low-contrast pairs, and
     pins the exact numeric drift between `integer_luminance_x10000_pure` and
     WCAG 2.1 gamma-linearized `relative_luminance`.
   - Verifies `compute_visible_range` for `total_rows == 0` and
     `overscan_rows == usize::MAX`, `VirtualizedListView` focus/selection
     clamping, and `VirtualizedTableView` horizontal scroll clamping.
   - Verifies `DesktopPrefsStore::load` accepts valid JSON padded to exactly
     `MAX_DESKTOP_PREFS_BYTES` (`65_536`) and rejects `65_537` bytes, plus
     `ComposerSurface` CRLF single-cluster stepping, Devanagari virama conjunct
     preservation, and `EnterSubmit` suppression while `ImeCompositionState::Composing`.

## Findings (Non-Blocking)

1. **`ef-ui-catalog::integer_luminance_x10000_pure` omits sRGB gamma
   linearization**: It applies BT.709 weights (`2126`, `7152`, `722`) directly
   to raw 8-bit sRGB channels without gamma decoding. For mid-gray
   `SrgbColor::rgb(128, 128, 128)`, `integer_luminance_x10000_pure` returns
   `5_019`, whereas WCAG 2.1 linearized `relative_luminance * 10_000` is below
   `2_200` (a `> 2_800` scaled-unit delta). Left unchanged here to avoid
   silently altering Kani-verified API behavior; consider a 256-entry lookup
   table in a dedicated follow-up if exact WCAG 2.1 integer parity is desired.
2. **`ef-rich-card-text/src/colorblind_and_keyword_spans.rs` contains
   `local_fnv1a_64`**: Candidate for Phase 2 consolidation onto
   `ef_core::digest::fnv1a_64` once `ef-core` is wired.

## Verification Gates

- `cargo fmt -p ef-rich-card-text -p ef-card-renderer-core -p ef-ui-catalog -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-rich-card-text -p ef-card-renderer-core -p ef-ui-catalog --all-targets -- -D warnings`: PASS (0 warnings, 4.53s)
- `cargo test -j 2 --offline --locked -p ef-rich-card-text -p ef-card-renderer-core -p ef-ui-catalog --lib --tests`: PASS (`143/143`)
  - `ef-rich-card-text`: `73/73` (lib `0`, `ascii_fallback_tests` `5`,
    `colorblind_and_keyword_spans_tests` `3`,
    `g140_rich_card_text_audit_tests` `3`, `g140_rich_card_text_qa_tests` `4`,
    `g141_mana_font_colorblind_qa` `5`, `g142_sec6_rich_text_qa` `3`,
    `mana_font_tests` `15`, `mana_symbol_and_reminder_wrap_bounds_tests` `3`,
    `rich_card_text_tests` `32`)
  - `ef-card-renderer-core`: `52/52` (lib `0`, `ascii_fallback_tests` `4`,
    `card_frame_layout_and_text_fit_bounds_tests` `2`, `card_renderer_tests` `32`,
    `g140_card_renderer_core_audit_tests` `2`,
    `g140_card_renderer_core_qa_tests` `3`, `g141_card_frame_layout_qa` `5`,
    `g142_sec6_card_frame_qa` `2`, `procedural_art_qa` `2`)
  - `ef-ui-catalog`: `18/18` (lib `9`,
    `catalog_entry_and_contrast_bounds_tests` `2`,
    `g140_ui_catalog_audit_tests` `4`, `g142_sec6_ui_catalog_qa` `3`)
- `python3 scripts/check_wall.py`: PASS (`3633 file(s) scanned, 0 violations`)
