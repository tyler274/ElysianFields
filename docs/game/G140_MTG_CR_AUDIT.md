# G140 Audit: `ef-mtg-cr`

## Scope

Audited all source files under `crates/ef-mtg-cr/src/` on branch
`feat/g140-mtg-cr-audit` (off `9a8762a3`):

- `lib.rs` (19 lines)
- `error.rs` (61 lines)
- `types.rs` (346 lines)
- `parser.rs` (445 lines)
- `cr_section_number_and_subrule_bounds.rs` (240 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Silent `char as u8` truncation in `validate_rule_number_bounds_pure` (`src/cr_section_number_and_subrule_bounds.rs`)**
   - Non-ASCII `char` values in `RuleNumber::letter` were previously truncated with `ch as u8`, allowing e.g. `'\u{0161}'` (low byte `0x61`) to alias `b'a'` inside `CrBoundsError::InvalidSubruleLetter`.
   - Added `const fn letter_error_byte(ch: char) -> u8` returning `ch as u8` for ASCII and `u8::MAX` for non-ASCII so error bytes can never alias valid ASCII bytes while preserving ASCII error bytes (such as `b'A'`/`b'Z'`) verbatim.
2. **Over-eager rule-line classification in `parse_rule_line` (`src/parser.rs`)**
   - Prose continuation lines starting with a rule-like prefix (e.g. `100.1, see also below.`, `100.2: colon continuation`, `100.foo prose line`) previously entered `RuleNumber::from_str` and aborted parsing with `InvalidRuleNumber`.
   - Restricted standard rule-line dispatch to `digit_len > 0` with either an empty suffix or a single lowercase ASCII letter so prose continuations remain attached cleanly while overflowing subrule numbers (e.g. `601.99999.`) still fail closed with `CrError::RuleNumberOverflow`.
   - Switched `line_no = idx + 1` to `idx.saturating_add(1)`.
3. **Pure-ASCII doc-comment cleanup (`src/types.rs`)**
   - Replaced all 10 `U+2013` en-dashes in `RuleSection` doc comments with ASCII `-` so all 5 `src/*.rs` files are strictly pure ASCII.
   - Verified `#![forbid(unsafe_code)]`, zero production `.unwrap()`/`.expect()`/`panic!`, and both `#[cfg(kani)]` harnesses intact.
4. **Non-blocking note**
   - `RuleNumber::from_str` accepts `sub == 0` (e.g. `"100.0"`), whereas `validate_rule_number_bounds_pure` enforces `MIN_CR_SUBRULE_ORDINAL == 1`. Preserved existing `FromStr` behavior to avoid surprising external callers.

## Regression Tests Added

- `crates/ef-mtg-cr/tests/g140_mtg_cr_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `non_ascii_subrule_letter_does_not_truncate_to_ascii`
  - `prose_continuation_starting_with_rule_prefix_does_not_abort_parse`
  - `overflowed_subrule_number_still_fails_closed`

## Offline Verification

- `cargo fmt -p ef-mtg-cr -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-cr --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.73s)
- `cargo test -j 2 -p ef-mtg-cr --lib --tests --offline --locked`: PASS (14/14: lib 0, `cr_section_number_and_subrule_bounds_tests` 2, `g140_mtg_cr_audit_tests` 3, `g140_mtg_cr_qa_tests` 3, `parse_official_cr` 6)
- `python3 scripts/check_wall.py`: PASS (3429 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 6 files pure ASCII, zero forbidden tokens`.
