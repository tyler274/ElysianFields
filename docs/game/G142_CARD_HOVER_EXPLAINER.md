# G142 Card Hover Explainer and ASCII Fit Helpers

## Scope
Wave `G142.32` adds reusable pure-Rust, zero-Bevy, `wasm32`-safe card hover
explanation helpers across `ef-arena-table-ux` and `ef-card-renderer-core`
without altering `Cargo.toml`, `Cargo.lock`, or existing public APIs.

## Added Modules
- `crates/ef-arena-table-ux/src/card_hover_explainer.rs`
  - `ColorblindPipBadge`, `colorblind_pip_badge`, `colorblind_pip_badges_for_cost`:
    maps `ef-arena-ux` mana glyphs to distinct colorblind-safe shape codes and
    pattern tags (`SUN`, `DROP`, `SKULL`, `FLAME`, `TREE`, `DIAMOND`, `CIRCLE`,
    `STAR`, `TAP_ARROW`, `UNTAP_ARROW`, `SPLIT`, `TWOBRID`, `PHY`, `SNOW`,
    `BOLT`, with explicit `UNKNOWN` fallback).
  - `ReminderFoldResult`, `fold_reminder_clauses`:
    depth-tracked balanced top-level `(...)` reminder folding that keeps nested
    parentheses grouped and leaves unclosed or stray parentheses safely visible.
  - `CardHoverExplainerInput`, `CardHoverExplainerTooltip`,
    `build_card_hover_explainer`:
    combines colorblind pip badges, reminder folding, `ef-arena-ux` oracle text
    fitting, and bounded keyword-chain extraction from the full oracle text
    (clamped to `MAX_EXPLAINER_DEPTH` and `MAX_EXPLAINER_CARDS`) with a
    deterministic 64-bit snapshot digest.
- `crates/ef-card-renderer-core/src/hover_fit.rs`
  - `HoverPipBadgeAscii`, `hover_pip_badge_ascii`:
    pairs `format_mana_pip_ascii` badges with distinct pure-ASCII colorblind
    shape tags across every `ManaPip` variant.
  - `HoverReminderFoldAscii`, `fold_hover_reminders_ascii`:
    sanitizes oracle text via `sanitize_card_text_ascii` before balanced
    reminder folding.
  - `HoverCardFitSummary`, `build_hover_card_fit_summary`:
    validates canonical non-overlapping frame boxes and dynamic oracle font
    step-down floor via `compute_frame_layout_report`, confirms pure-ASCII
    output, and computes a deterministic `fnv1a_64` digest.

## Verification
- Targeted regression suites:
  - `crates/ef-arena-table-ux/tests/g142_card_hover_explainer_qa.rs` (4 tests)
  - `crates/ef-card-renderer-core/tests/g142_hover_card_fit_qa.rs` (4 tests)
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-arena-table-ux -p ef-card-renderer-core -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-arena-table-ux -p ef-card-renderer-core --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-arena-table-ux -p ef-card-renderer-core --lib --tests`: PASS (88/88)
    - `ef-arena-table-ux`: 32/32 (lib 0, `ascii_snapshot_tests` 2, `bevy_plugin_tests` 0, `complex_board_clarity_ux_tests` 3, `g140_arena_table_ux_audit_tests` 2, `g140_arena_table_ux_qa_tests` 3, `g142_card_hover_explainer_qa` 4, `table_ux_tests` 18)
    - `ef-card-renderer-core`: 56/56 (lib 0, `ascii_fallback_tests` 4, `card_frame_layout_and_text_fit_bounds_tests` 2, `card_renderer_tests` 32, `g140_card_renderer_core_audit_tests` 2, `g140_card_renderer_core_qa_tests` 3, `g141_card_frame_layout_qa` 5, `g142_hover_card_fit_qa` 4, `g142_sec6_card_frame_qa` 2, `procedural_art_qa` 2)
  - `python3 scripts/check_wall.py`: PASS (3660 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 7 added/edited files)
