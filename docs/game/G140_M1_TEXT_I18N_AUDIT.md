# G140 M1 Text i18n Audit

Crate: `crates/m1-text-i18n`
Scope: `src/`, `tests/g140_m1_text_i18n_audit_tests.rs`, `docs/game/G140_M1_TEXT_I18N_AUDIT.md`
Base commit: `743bf4e3`

## Findings and Fixes

1. **Non-finite float sanitization (`src/composer.rs`)**:
   - Added `finite_or(value, fallback)` and applied it in `handle_update_viewport`, `handle_soft_keyboard`, `handle_background`, and `compute_layout_with_scroll` so `NaN` and `+/-Inf` viewport dimensions, keyboard insets, and scroll offsets cannot poison `CaretRect` or `ComposerLayoutSnapshot`.
   - Updated `push_bounded` to use `while queue.len() >= max_depth.max(1)` so overfilled queues trim cleanly.
2. **Overflow-safe windowing and counters (`src/plugin.rs`, `src/benchmark.rs`, `src/grapheme.rs`, `src/locale.rs`, `src/composer.rs`)**:
   - Switched `TranscriptFeedState::seed_turns`, `append_delta`, and `visible_turns` to saturating arithmetic (handles `visible_window_len == usize::MAX` safely).
   - Switched `run_streaming_typing_benchmark` accumulators, counters, and `idle_view_syncs` subtraction to saturating math.
   - Switched `line_column_at`, `offset_for_line_column`, `FontFamily::{core_eager_bundle_kib,total_all_scripts_kib}`, `LineDown`, and `total_lines` to saturating math.
3. **ASCII hygiene (`src/benchmark.rs`, `src/composer.rs`, `src/locale.rs`)**:
   - Replaced 3 non-ASCII en dashes in `src/benchmark.rs` doc comments and 17 non-ASCII em dashes in `src/locale.rs` doc comments with ASCII hyphens.
   - Escaped the 3 closing punctuation literals in `src/composer.rs` (`is_closing_punctuation`) as `\u{060C}`, `\u{06D4}`, and `\u{0964}`.
   - Preserved the intentional 17-locale multilingual `synthetic_sample` strings in `src/locale.rs`.
4. **Preserved invariants**:
   - Crate-root `#![forbid(unsafe_code)]` and both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/glyph_run_and_wrap_bounds.rs` remain intact.

## Tests Added

`crates/m1-text-i18n/tests/g140_m1_text_i18n_audit_tests.rs` (3 tests):
- `composer_sanitizes_non_finite_viewport_and_keyboard_insets`
- `transcript_feed_handles_max_visible_window_without_overflow`
- `locale_metadata_is_ascii_and_free_of_gated_tokens`

## Verification

- `cargo fmt -p m1-text-i18n -- --check`: PASS
- `cargo clippy -j 2 -p m1-text-i18n --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p m1-text-i18n --lib --tests --offline --locked`: 23 passed, 0 failed (`2` unit, `3` `g140_m1_text_i18n_audit_tests`, `3` `g140_m1_text_i18n_qa_tests`, `2` `glyph_run_and_wrap_bounds_tests`, `13` `text_i18n_qualification`)
- `python3 scripts/check_wall.py`: 3489 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
