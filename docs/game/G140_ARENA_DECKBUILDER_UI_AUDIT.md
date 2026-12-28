# G140 Arena Deckbuilder UI Audit

Scope: `crates/ef-arena-deckbuilder-ui/src/`

## Findings and Hardening Changes

1. **Integer overflow in `count_all_copies_in_deck` (`state.rs`)**:
   - Replaced unchecked `+= entry.quantity` with `saturating_add` to match `count_indicator` and `compute_legality_view` when card quantities approach `u32::MAX` across sections.
   - Switched `next_id += 1` in `compute_legality_view` to `saturating_add(1)`.

2. **Stale Rule-0 overrides on `load_saved_deck` (`state.rs`)**:
   - When loading a saved deck whose `rule0_snapshot` is `None`, previously the prior deck's Rule-0 overrides (house bans, unbans, copy limits) remained active.
   - Hardened to reset `rule0_editor.overrides` to `Rule0OverridePayload::from_format_defaults(record.format)`, clear `active_preset`, `has_uncommitted_changes`, `detected_import_format`, and `import_warnings`.

3. **Stale error banner across format switches (`state.rs`)**:
   - Cleared `last_error` in `DeckbuilderInput::SelectFormat`.

4. **Pure-ASCII bounded diagnostics and warning cap (`state.rs`)**:
   - Added `MAX_DECKBUILDER_DIAG_BYTES` (`256`), `MAX_IMPORT_WARNINGS` (`64`), and internal `sanitize_ascii_diag(raw, max_bytes)` mapping control and non-ASCII characters to `'?'` with safe byte truncation.
   - Applied to `handle_mtga_import` errors, `handle_universal_import` errors and `import_warnings`, and `fail_op`.

5. **Copy-limit / restricted badge precedence over `Rule0Allowed` (`state.rs`)**:
   - When a standard-banned card is rescued via Rule-0 (`Rule0Allowed`) and also exceeds `copy_limit` or the restricted 1-copy limit, its card badge now upgrades to `CardLegalityBadge::Restricted` (instead of remaining `Rule0Allowed` while an error issue is emitted).

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/ef-arena-deckbuilder-ui/src/`.
- Zero `.unwrap()`, `.expect()`, `panic!`, or unchecked string slicing across `src/`.
- Pure-integer analytics and exact `u128` hypergeometric math with zero floats.

## Regression Tests

- `crates/ef-arena-deckbuilder-ui/tests/g140_deckbuilder_ui_audit_tests.rs`:
  - `count_all_copies_saturates_without_overflow_panic`
  - `load_saved_deck_without_rule0_snapshot_resets_stale_overrides_and_errors`
  - `diagnostics_are_pure_ascii_bounded_and_cleared_on_format_switch`
  - `rule0_unban_does_not_mask_copy_limit_violation_badge`
