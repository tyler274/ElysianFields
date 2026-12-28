# G140.237: `ef-mtg-importer` Trailing-Newline Line-Bound Fix

## Root Cause
In `validate_raw_import_bounds` (`crates/ef-mtg-importer/src/universal_import_bounds_and_sanitization.rs`), the early-exit guard inside the `\n` byte scan checked `if line_count >= MAX_IMPORT_LINES` before checking `raw.ends_with('\n')`. A payload with exactly `MAX_IMPORT_LINES` (`2_048`) lines terminated by a trailing `\n` therefore triggered `Err(TooManyLines { line_count: 2049 })`, whereas `2_048` lines without a trailing `\n` returned `Ok(2048)`.

## Fix
- Changed the early-exit guard inside the `\n` loop to `if line_count > MAX_IMPORT_LINES { return Err(DecklistImportBoundsError::TooManyLines { line_count }); }`.
- Trailing-newline payloads with `2_048` lines now finish the loop, compute `total_lines = 2048`, pass `validate_import_envelope_pure`, and return `Ok(2048)`.
- Payloads with `2_049` lines fail closed with `Err(TooManyLines { line_count: 2049 })` both with and without a trailing `\n`.
- Both `#[kani::proof]` harnesses remain unchanged.

## Verification
- Updated `crates/ef-mtg-importer/tests/g140_mtg_importer_qa_tests.rs` to assert `Ok(MAX_IMPORT_LINES)` for both trailing-newline and no-trailing-newline 2,048-line inputs and `Err(TooManyLines { line_count: 2049 })` for both 2,049-line variants.
- Updated `docs/game/G140_MTG_IMPORTER_QA.md` to mark the finding resolved.
