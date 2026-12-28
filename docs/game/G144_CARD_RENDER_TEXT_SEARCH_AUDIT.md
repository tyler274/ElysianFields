# G144.18 Card Render, Rich Text, Explainer, and Search Audit

Offline sanitization, bounds, and determinism audit across four crates on branch
`feat/g144-card-render-text-search-audit` (base `ecb8dcf8`).
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Production Fixes

1. `crates/ef-card-renderer-core/src/ascii_fallback.rs` (`sanitize_card_text_ascii`)
   - Filtered raw ASCII control characters other than `\n`, `\r`, and `\t` (blocking NUL, BEL,
     and ANSI escape `\x1b` passthrough).
   - Extended invisible/bidi stripping to drop soft hyphen (`\u{00AD}`), Arabic letter mark
     (`\u{061C}`), Mongolian vowel separator (`\u{180E}`), LRM/RLM (`\u{200E}..=\u{200F}`),
     bidi embeddings/overrides (`\u{202A}..=\u{202E}`), word joiner / format operators / bidi
     isolates (`\u{2060}..=\u{2069}`), and BOM (`\u{FEFF}`) instead of emitting `'?'`.
2. `crates/ef-rich-card-text/src/ascii_fallback.rs` (`sanitize_to_ascii`)
   - Applied the same ASCII control-char filter (preserving `\n`, `\r`, `\t`) and extended
     invisible/bidi stripping (`\u{00AD}`, `\u{061C}`, `\u{180E}`, `\u{200B}..=\u{200F}`,
     `\u{202A}..=\u{202E}`, `\u{2060}..=\u{2069}`, `\u{FEFF}`).
3. `crates/ef-mechanic-explainer/src/ascii_fallback.rs` (`push_sanitized_ascii`)
   - Already stripped raw ASCII control chars cleanly; extended invisible/bidi stripping to
     include `\u{00AD}`, `\u{061C}`, `\u{180E}`, and `\u{2060}..=\u{2065}`.
4. `crates/ef-card-search-filter`
   - Verified recursion depth caps (`MAX_PARSER_RECURSION_DEPTH`), byte/nesting bounds
     (`MAX_QUERY_BYTES`, `MAX_QUERY_NESTING_DEPTH`), non-ASCII / RLO rejection in
     `parse_arena_query`, panic-freedom on malformed queries, and deterministic digests.
   - Zero blocking defects found. Non-blocking note: `parse_arena_query` checks `is_ascii()`
     without a dedicated ASCII control-character error variant; adding one later would avoid
     reusing `NonAsciiInput`.

## Added Test Suites

1. `crates/ef-card-renderer-core/tests/g144_card_render_bidi_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
2. `crates/ef-rich-card-text/tests/g144_rich_text_bidi_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)
3. `crates/ef-mechanic-explainer/tests/g144_explainer_bidi_qa.rs` (1 test, `#![forbid(unsafe_code)]`)
4. `crates/ef-card-search-filter/tests/g144_card_search_sanitization_qa.rs` (2 tests, `#![forbid(unsafe_code)]`)

## Verification Results

Commands executed offline via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

| Gate | Result |
| --- | --- |
| `cargo fmt -p ef-card-renderer-core -p ef-rich-card-text -p ef-mechanic-explainer -p ef-card-search-filter -- --check` | PASS |
| `cargo clippy -j 2 --offline --locked -p ef-card-renderer-core -p ef-rich-card-text -p ef-mechanic-explainer -p ef-card-search-filter --all-targets -- -D warnings` | PASS (0 warnings, 2.70s) |
| `cargo test -j 2 --offline --locked -p ef-card-renderer-core -p ef-rich-card-text -p ef-mechanic-explainer -p ef-card-search-filter --lib --tests` | PASS (243/243, 25.92s build) |
| `python3 scripts/check_wall.py` | PASS (`3893 file(s) scanned, 0 violations`) |

Per-crate and per-binary test breakdown:

- `ef-card-renderer-core`: **61/61**
  - `src/lib.rs`: 0
  - `tests/ascii_fallback_tests.rs`: 4
  - `tests/card_frame_layout_and_text_fit_bounds_tests.rs`: 2
  - `tests/card_renderer_tests.rs`: 32
  - `tests/g140_card_renderer_core_audit_tests.rs`: 2
  - `tests/g140_card_renderer_core_qa_tests.rs`: 3
  - `tests/g141_card_frame_layout_qa.rs`: 5
  - `tests/g142_hover_card_fit_qa.rs`: 4
  - `tests/g142_sec6_card_frame_qa.rs`: 2
  - `tests/g143_card_renderer_qa.rs`: 3
  - `tests/g144_card_render_bidi_qa.rs`: 2
  - `tests/procedural_art_qa.rs`: 2
- `ef-card-search-filter`: **60/60**
  - `src/lib.rs`: 0
  - `tests/arena_query_parser_and_filter_bounds_tests.rs`: 6
  - `tests/commander_lapidary_facets_tests.rs`: 2
  - `tests/g140_card_search_filter_audit_tests.rs`: 3
  - `tests/g140_card_search_filter_qa_tests.rs`: 3
  - `tests/g141_card_search_qa.rs`: 2
  - `tests/g143_search_filter_qa.rs`: 2
  - `tests/g143_search_sanitization_qa.rs`: 2
  - `tests/g144_card_search_sanitization_qa.rs`: 2
  - `tests/query_bounds_and_ci_soundness_tests.rs`: 2
  - `tests/search_filter.rs`: 36
- `ef-mechanic-explainer`: **45/45**
  - `src/lib.rs`: 0
  - `tests/ascii_fallback_tests.rs`: 5
  - `tests/explainer_tests.rs`: 28
  - `tests/g140_mechanic_explainer_audit_tests.rs`: 3
  - `tests/g140_mechanic_explainer_qa_tests.rs`: 3
  - `tests/g144_explainer_bidi_qa.rs`: 1
  - `tests/nested_commander_explainer_tests.rs`: 3
  - `tests/tooltip_depth_and_cr_citation_bounds_tests.rs`: 2
- `ef-rich-card-text`: **77/77**
  - `src/lib.rs`: 0
  - `tests/ascii_fallback_tests.rs`: 5
  - `tests/colorblind_and_keyword_spans_tests.rs`: 3
  - `tests/g140_rich_card_text_audit_tests.rs`: 3
  - `tests/g140_rich_card_text_qa_tests.rs`: 4
  - `tests/g141_mana_font_colorblind_qa.rs`: 5
  - `tests/g142_sec6_rich_text_qa.rs`: 3
  - `tests/g143_rich_card_text_qa.rs`: 2
  - `tests/g144_rich_text_bidi_qa.rs`: 2
  - `tests/mana_font_tests.rs`: 15
  - `tests/mana_symbol_and_reminder_wrap_bounds_tests.rs`: 3
  - `tests/rich_card_text_tests.rs`: 32
