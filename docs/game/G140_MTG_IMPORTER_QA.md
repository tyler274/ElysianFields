# G140.231: `ef-mtg-importer` QA Verification

## Scope
Integration QA suite in `crates/ef-mtg-importer/tests/g140_mtg_importer_qa_tests.rs` exercising the public API of `ef-mtg-importer` with zero source edits and zero new dependencies.

## Verified Invariants
- **Universal Import Bounds, Sanitization, and Commander Limits**:
  - `validate_import_envelope_pure` and `validate_raw_import_bounds` enforce `MAX_IMPORT_BYTES` (`262_144`) and `MAX_IMPORT_LINES` (`2_048`) fail-closed.
  - `is_allowed_import_byte` permits only `\t`, `\n`, `\r`, and printable ASCII `0x20..=0x7E`.
  - `sanitize_import_line` and `normalize_card_key` strip forbidden control bytes and `<...>` markup, collapse whitespace, fold case, and drop apostrophes.
  - `extract_commanders` and `validate_commander_count_pure` enforce `0..=2` unique normalized commanders and ignore blank or markup-only entries.
  - `prepare_universal_decklist_import` produces deterministic, input-sensitive `digest_u64` fingerprints.
- **Multi-Format Parsing and Auto-Detect Dispatch**:
  - `parse_auto_detect` agrees with explicit `parse_set_import` for Scryfall list and MTGJSON set payloads.
  - `synthesize_set_rules` emits deterministic `import_hash` digests across repeated runs.
- **Deterministic Error Handling**:
  - Malformed JSON returns `ImporterError::InvalidJson`.
  - Empty `AtomicCards` objects and empty top-level JSON arrays return `ImporterError::EmptyImport` via `parse_auto_detect`.
  - Both explicit `parse_set_import` and `parse_auto_detect` fail closed with `ImporterError::EmptyImport` on empty `cards`/`data` arrays across all four formats (`MtgJsonSet`, `MtgJsonAtomic`, `ScryfallList`, `CustomHsrSet`), while `MtgJsonSet` preserves `ImporterError::MissingField` precedence on blank `code` or card `name`.
  - Unrecognized objects and non-object JSON arrays return `ImporterError::UnrecognizedFormat`.

## Observed Findings (No `src/` Edit)
- **Resolved Off-by-One in `validate_raw_import_bounds`**: Fixed in G140.237 (see `docs/game/G140_MTG_IMPORTER_TRAILING_NEWLINE_FIX.md`); `MAX_IMPORT_LINES` (`2_048`) lines with or without a trailing `\n` now return `Ok(2048)` while `2_049` lines fail closed with `TooManyLines { line_count: 2049 }`.
- **Resolved `sanitize_import_line` Script/Style Block Stripping**: Fixed in G140.270 (see `docs/game/G140_MTG_IMPORTER_SCRIPT_SANITIZE.md`); `<script>...</script>` and `<style>...</style>` block contents are dropped case-insensitively (fail-closed when unclosed) while self-closing tags and non-matching tag prefixes remain intact.
