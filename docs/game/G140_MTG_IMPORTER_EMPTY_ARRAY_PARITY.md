# G140 MTG Importer Empty Array Parity

## Root Cause

In `crates/ef-mtg-importer/src/formats.rs`, `parse_auto_detect` returned
`Err(ImporterError::EmptyImport)` for `{"data":{}}` and `[]`, while the four individual format
parsers (`parse_mtgjson_set`, `parse_mtgjson_atomic`, `parse_scryfall_list`, and
`parse_custom_hsr_set`) returned `Ok(NormalizedSetImport { cards: vec![], .. })` on empty
`cards`/`data` arrays (both via `parse_set_import` and when dispatched by `parse_auto_detect`).

## Fix

- `crates/ef-mtg-importer/src/formats.rs`: added `if cards.is_empty() { return Err(ImporterError::EmptyImport); }`
  immediately before returning `Ok(NormalizedSetImport { .. })` in all four format parsers,
  preserving `MissingField` validation precedence on blank `code`/`name` fields and keeping all
  `#[kani::proof]` harnesses untouched.
- `crates/ef-mtg-importer/tests/g140_mtg_importer_qa_tests.rs`: updated assertions to verify
  `Err(ImporterError::EmptyImport)` consistently across explicit `parse_set_import` and
  `parse_auto_detect` for `MtgJsonSet`, `ScryfallList`, and `CustomHsrSet`, while preserving
  `MissingField` precedence.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-importer -- --check`
- `cargo clippy -j 2 -p ef-mtg-importer --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mtg-importer --offline --locked`
- `cargo test -j 2 -p ef-mtg-importer --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
