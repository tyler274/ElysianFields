# G140 UI Catalog Audit (`ef-ui-catalog`)

## Scope

Full read-through security, bounds, overflow/underflow, non-finite float,
UTF-8 safety, determinism, `#![forbid(unsafe_code)]`, and clean-room audit of
`crates/ef-ui-catalog` (`a11y.rs`, `catalog_entry_and_contrast_bounds.rs`,
`composer.rs`, `i18n.rs`, `lib.rs`, `motion.rs`, `plugin.rs`, `prefs.rs`,
`shortcuts.rs`, `theme.rs`, `virtualized.rs`, and existing integration tests).

## Findings and Fixes

1. **`virtualized.rs` (High - non-finite float propagation and overflow)**:
   - `compute_visible_range`, `VirtualizedListView`, and `VirtualizedTableView`
     allowed `NaN`/`Infinity` values to persist in `scroll_offset_px`,
     `viewport_height_px`, `row_height_px`, `horizontal_scroll_px`, and
     `total_width_px`, and allowed large `total_rows * row_height_px` products
     to overflow to `f32::INFINITY`.
   - Added `sanitize_positive_min`, `sanitize_finite_nonneg`, and
     `safe_mul_height`, switched `visible_count` and `move_focus_next` to
     `saturating_add(1)`, and ignored non-finite scroll deltas.

2. **`composer.rs` (High - UTF-8 boundary panics and non-finite insets)**:
   - `next_cluster_boundary` and `ComposerSurface::display_text` sliced
     directly on untrusted/public byte offsets, risking a panic on mid-scalar
     UTF-8 offsets. `ImePreedit` similarly clamped `cursor_offset` only by
     byte length.
   - Added `floor_char_boundary` and applied it in `next_cluster_boundary`,
     `display_text`, and `ComposerAction::ImePreedit`.
   - Hardened `set_soft_keyboard_insets` and `visible_height_above_keyboard`
     to reject `NaN`/`Infinity`.

3. **`prefs.rs` (Medium - unbounded disk read on load)**:
   - `DesktopPrefsStore::load` previously called `std::fs::read_to_string`
     with no size cap.
   - Added and re-exported `MAX_DESKTOP_PREFS_BYTES` (`64 * 1024`), checking
     both `file.metadata().len()` and reading via `Read::take(limit + 1)` so
     oversized or growing files fail fast with `DesktopPrefsError::Io`.

4. **`a11y.rs` (Medium - unbounded history and counter saturation)**:
   - `PoliteLiveQueue::emitted` grew without bound across long streaming
     sessions. Added `PoliteLiveQueue::MAX_EMITTED_HISTORY = 1024` and evicted
     the oldest entry on overflow.
   - Switched `key_counts`, `interactive_nodes`, `chunks`, and `next_seq`
     increments to `saturating_add(1)`.

5. **`motion.rs` (Low - counter saturation)**:
   - Switched `IdleRedrawGate::consume_frame` counters (`idle_ticks_skipped`,
     `frames_rendered`) to `saturating_add(1)`.

6. **`shortcuts.rs` (Low - ASCII doc comment cleanup)**:
   - Replaced two `U+00A7` section glyphs in doc comments with ASCII `sec.`.

## Preserved Invariants

- `#![forbid(unsafe_code)]` remains active at crate root (`lib.rs`).
- `catalog_entry_and_contrast_bounds.rs` and both zero-escape `#[cfg(kani)]`
  harnesses are untouched.
- Intentional 12-locale Unicode UI translations in `i18n.rs` and existing
  Unicode composer unit tests in `lib.rs` are preserved intact.
- Zero new dependencies, zero `Cargo.toml` or `Cargo.lock` modifications.

## Verification

- `crates/ef-ui-catalog/tests/g140_ui_catalog_audit_tests.rs` verifies
  non-finite virtualization sanitization, mid-UTF-8 cluster/IME safety,
  bounded `PoliteLiveQueue` retention, and oversized preferences rejection.
- Gate verification results are recorded in the commit review handoff.
