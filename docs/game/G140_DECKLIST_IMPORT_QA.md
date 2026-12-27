# G140.116: `ef-decklist-import` QA Verification

## Scope
Integration QA suite in `crates/ef-decklist-import/tests/g140_decklist_import_qa_tests.rs` exercising the public API of `ef-decklist-import` with zero source edits and zero new dependencies.

## Verified Invariants
- **Standard Format Parsing and Digest Round-Trip**:
  - Auto-detection and import succeed for Moxfield, Archidekt, and MTG Arena decklist formats with exact commander, mainboard, and sideboard counts.
  - Round-tripping through `export_decklist` and `export_universal_decklist` preserves the canonical `ImportedDecklist::compute_digest()` value and produces pure-ASCII output.
  - `showcase_import_report()` is deterministic, reports all round-trips passing with non-zero digests, and round-trips cleanly as pure-ASCII JSON.
- **Malformed Lines and Input/Quantity Bounds**:
  - `import_decklist` rejects empty and BOM-plus-whitespace input with `ImportError::EmptyInput`.
  - `check_import_input_bounds_pure`, `is_valid_line_quantity_pure`, and `validate_raw_decklist_bounds` enforce `MAX_IMPORT_BYTES`, `MAX_IMPORT_LINES`, and `1..=MAX_LINE_QUANTITY`, rejecting empty input, oversized payloads, excessive line counts, zero/negative/excessive quantities, and standalone quantity lines.
- **Commander 100-Card Pre-Audit and WUBRG Color Identity**:
  - `is_card_ci_within_commander_pure` matches exact bitmask subset semantics across all `0..=CI_ALL` combinations.
  - `fold_duplicate_entries` normalizes case and outer whitespace.
  - `preaudit_commander_import` validates a legal 100-card Commander list, detects off-color cards and singleton violations, and rejects reserved color-identity mask bits fail-closed.
