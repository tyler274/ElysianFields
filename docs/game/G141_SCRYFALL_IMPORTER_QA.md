# G141.66 Scryfall Bulk Ingest & MTG Importer QA

Crates:
- `crates/ef-scryfall-bulk-ingest` (`tests/g141_scryfall_ingest_qa.rs`)
- `crates/ef-mtg-importer` (`tests/g141_mtg_importer_qa.rs`)

## Verified Invariants

### `ef-scryfall-bulk-ingest`
1. **Chunk-size clamping, cursor slicing & exact accounting (`bulk_ingest_chunk_and_schema_bounds.rs`)**:
   - `clamp_scryfall_chunk_size_pure` clamps to `[1, 4_096]`.
   - `slice_scryfall_cursor_clamped_pure` handles `usize::MAX` without overflow; `slice_scryfall_cursor_checked_pure` fails closed on overflow and out-of-bounds slices.
   - `ScryfallIngestAccounting::validate_conservation_pure` and `validate_ingest_stats_conservation` enforce exact `u128` conservation (`accepted + skipped + rejected == total`).
2. **Offline bulk JSON, layouts & malformed inputs (`parser.rs`, `index.rs`)**:
   - Parses `normal` and `split` multi-face layouts cleanly with conserved stats.
   - Rejects malformed JSON arrays and reports exact failing JSONL line number (`BulkIngestError::JsonlLine`).
   - `showcase_scryfall_bulk_ingest` is deterministic and serializes to pure ASCII.

### `ef-mtg-importer`
1. **Bounds, sanitization & commander extraction (`universal_import_bounds_and_sanitization.rs`)**:
   - `validate_import_envelope_pure` and `validate_raw_import_bounds` enforce `MAX_IMPORT_BYTES` (`262_144`) and `MAX_IMPORT_LINES` (`2_048`).
   - `is_allowed_import_byte` rejects C0 controls (except `\t`, `\n`, `\r`) and `DEL` (`0x7F`).
   - `sanitize_import_line` strips `<script>...</script>`, unclosed `<STYLE>` blocks, HTML tags, and control bytes; `normalize_card_key` drops apostrophes and normalizes separators.
   - `extract_commanders` rejects duplicate and `> 2` commanders; `prepare_universal_decklist_import` is deterministic.
2. **SHA-256 & Git-LFS pointer integrity (`lfs_pack.rs`, `hash.rs`)**:
   - `sha256_hex(b"abc")` matches the NIST vector (`ba7816bf...f20015ad`).
   - `format_lfs_pointer` emits valid Git-LFS v1 pointer headers with matching OID and size.

## Notes (Zero Fabricated Claims)

1. `ef-scryfall-bulk-ingest` does not expose a SHA-256 digest function (SHA-256 lives in `ef-mtg-importer::sha256_hex` and `ef-core::digest::sha256`).
2. `ef-mtg-importer/src/hash.rs` is a local SHA-256 implementation (`ef-core` is already a dep via `universal_import_bounds_and_sanitization.rs`); consolidating it to `ef_core::digest::sha256` is a clean future DRY opportunity.

## Verification Results

- `cargo fmt -p ef-scryfall-bulk-ingest -p ef-mtg-importer -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-scryfall-bulk-ingest -p ef-mtg-importer --all-targets -- -D warnings`: PASS (0 warnings, 0.52s)
- `cargo test -j 2 --offline --locked -p ef-scryfall-bulk-ingest -p ef-mtg-importer --lib --tests`: PASS (61/61: `ef-scryfall-bulk-ingest` 42/42, `ef-mtg-importer` 19/19)
- `python3 scripts/check_wall.py`: PASS (3589 file(s) scanned, 0 violations)
