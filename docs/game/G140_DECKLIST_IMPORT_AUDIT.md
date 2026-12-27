# G140 `ef-decklist-import` Audit

Deep code, logic, parser/quantity/payload/OOM/UTF-8 bounds, and clean-room audit of `crates/ef-decklist-import/src/` (including `src/parsers/`).

## Findings and Fixes

1. **`crates/ef-decklist-import/src/lib.rs` & `src/universal.rs`**
   - Added `MAX_RAW_IMPORT_BYTES` (`4 MiB`), `MAX_RAW_IMPORT_LINES` (`8_192`), and `check_raw_import_limits` enforced at the entry of both `import_decklist` and `import_universal_decklist` to fail closed on oversized payloads without breaking exhaustive `ImportError` matching.
2. **`crates/ef-decklist-import/src/parser_bounds_and_preaudit.rs`**
   - Added `!digits.is_empty()` guard in `parse_leading_quantity` so standalone `"x"` / `"X"` tokens (such as `"SB:x ..."`) do not produce an empty-string `parse::<u32>()` error.
3. **`crates/ef-decklist-import/src/parsers/text_common.rs`**
   - Escaped literal `U+2605` star symbol in `looks_like_collector_number` as `\u{2605}` (bit-identical runtime matching, pure ASCII source).
   - Reordered `strip_suffix(')')` before `rfind('(')` in `parse_edhrec_category_header` so `stripped[open + 1..]` is manifestly in bounds.
4. **`crates/ef-decklist-import/src/normalize.rs`**
   - Escaped all non-ASCII Latin/quote literals in doc comments and `push_folded_char` match arms as `\u{XXXX}` so all 24 `src/**/*.rs` files are strictly pure ASCII with bit-identical folding behavior.
5. **`crates/ef-decklist-import/src/commander_partner_and_gem_tags.rs`**
   - Switched `checked_cards` increment in `precheck_deck_color_identity` to `saturating_add(1)`.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, 100% pure ASCII across all 24 `src/**/*.rs` files, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe`, zero new duplicate hash/PRNG helpers, and all 4 zero-escape `#[cfg(kani)]` harnesses in `commander_partner_and_gem_tags.rs` (2) and `parser_bounds_and_preaudit.rs` (2) untouched.
- Added focused regression coverage in `crates/ef-decklist-import/tests/g140_decklist_import_audit_tests.rs`.
