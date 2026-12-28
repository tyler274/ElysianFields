# G144.88 Audit: Viewport Plan, Roguelike PvPvE, Scryfall Bulk, and Set Ingest CLI

Scope:
- `crates/ef-render-viewport-plan`
- `crates/ef-roguelike-pvpve`
- `crates/ef-scryfall-bulk-ingest`
- `crates/ef-set-ingest-cli`

## Production Findings and Fixes

1. **`crates/ef-scryfall-bulk-ingest/src/normalize.rs`** (`ascii_display_text`, `fold_card_name`):
   - **Defect**: `ascii_display_text` short-circuited on `raw.is_ascii()`, returning ASCII control bytes un-sanitized. `fold_card_name` did not strip control or invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`), allowing obfuscated duplicate names to bypass folding and deduplication.
   - **Fix**: Restricted the `ascii_display_text` borrowed fast-path to printable ASCII (plus `\n` and `\t`) and stripped control and invisible/bidi format characters inside `fold_card_name`.

2. **`crates/ef-roguelike-pvpve/src/extraction.rs`** (`ExtractionVaultProfileV1::validate_fields`) & **`crates/ef-roguelike-pvpve/src/state.rs`** (`PvPvERaidState::handle_slip_curio`):
   - **Defect**: Rejected `char::is_control`, but accepted invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) in `player_id` and `curio_id`.
   - **Fix**: Rejected those format/bidi characters alongside `char::is_control`.

## Audit-Clean Crates

- **`crates/ef-render-viewport-plan`**: Zero `unsafe`, zero formal escapes, even-aligned bounded viewport scaling, overflow-safe `u128` pass-budget allocation, NaN/Inf rejection in hosiery specs, and Kahn DAG cycle validation.
- **`crates/ef-set-ingest-cli`**: Zero `unsafe`, zero formal escapes, strict digest/cursor/monotonicity enforcement on checkpoints, overflow-checked ingestion accounting, and bounded collector ranges.

## Regression QA Suites Added

- `crates/ef-render-viewport-plan/tests/g144_render_viewport_plan_audit_qa.rs` (2 tests)
- `crates/ef-roguelike-pvpve/tests/g144_roguelike_pvpve_audit_qa.rs` (2 tests)
- `crates/ef-scryfall-bulk-ingest/tests/g144_scryfall_bulk_audit_qa.rs` (2 tests)
- `crates/ef-set-ingest-cli/tests/g144_set_ingest_cli_audit_qa.rs` (2 tests)
