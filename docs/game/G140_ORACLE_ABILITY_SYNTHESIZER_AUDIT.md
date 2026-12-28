# G140 Audit: `ef-oracle-ability-synthesizer`

## Scope

Audited all source files under `crates/ef-oracle-ability-synthesizer/src/` on branch
`feat/g140-oracle-ability-synthesizer-audit` (off `6ea35c13`):

- `lib.rs` (63 lines)
- `ir.rs` (572 lines)
- `parser.rs` (1,323 lines)
- `telemetry.rs` (262 lines)
- `ability_ast_depth_and_cost_bounds.rs` (388 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)
- `tests.rs` (775 lines; existing tests untouched)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Field-delimiter collision and wasted reallocation in `compute_ir_digest` (`src/parser.rs`)**
   - Replaced unframed `parts.join("\x1f")` encoding with length-prefixed framing (`<len>:<field>|`) for `card_name`, `mana_cost`, and `type_line`, preventing collisions when field contents contain `\x1f`.
   - Removed the redundant `buf.shrink_to_fit()` call immediately preceding `fnv1a_64_str(&buf)`.
2. **Repeated prefix stripping in `extract_board_wipe` (`src/parser.rs`)**
   - Replaced `str::trim_start_matches("destroy all ")`, `trim_start_matches("exile all ")`, and `trim_start_matches("return all ")` (which strip repeated occurrences in a loop) with single-pass `str::strip_prefix(...)`.
3. **Empty-needle non-termination guards and slice safety (`src/parser.rs`)**
   - Added early returns in `replace_word_boundary` and `contains_word` when `needle` / `word_lower` is empty.
   - Switched `extract_after_keyword` from direct byte slicing to `sentence.get(idx + needle_ci.len()..)?`.
   - Replaced `line.splitn(2, ',').collect::<Vec<_>>()` in `parse_replacement_clauses` with allocation-free `line.split_once(',')`.
   - Switched `ability_word_is_landfall` to lowercase once instead of twice.
4. **Saturating arithmetic hygiene (`src/parser.rs`, `src/telemetry.rs`)**
   - Switched `recognized_count` in `synthesize_card_ir` and grade/histogram counters plus `coverage_bps` weighting in `synthesize_batch_report` to saturating arithmetic and `u32::try_from(...).unwrap_or(10_000)`.
5. **Pure-ASCII production source cleanup (`src/ir.rs`, `src/parser.rs`, `src/telemetry.rs`)**
   - Replaced non-ASCII doc-comment glyphs (`U+2014`, `U+2212`, `U+2022`) with ASCII (`-`, `*`).
   - Escaped runtime Unicode literals in `parser.rs` and `telemetry.rs` as `\u{2014}` and `\u{2022}` so runtime matching and showcase output remain bit-identical.
   - Verified `#![forbid(unsafe_code)]`, zero production `.unwrap()`/`.expect()`/`panic!`, reuse of `ef_core::digest::{fnv1a_64, fnv1a_64_str}`, and both `#[cfg(kani)]` harnesses intact.

## Regression Tests Added

- `crates/ef-oracle-ability-synthesizer/tests/g140_oracle_ability_synthesizer_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `ir_digest_prevents_field_delimiter_collisions`
  - `board_wipe_strips_prefix_only_once`
  - `unicode_and_empty_inputs_never_panic_or_loop`

## Offline Verification

- `cargo fmt -p ef-oracle-ability-synthesizer -- --check`: PASS
- `cargo clippy -j 2 -p ef-oracle-ability-synthesizer --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-oracle-ability-synthesizer --lib --tests --offline --locked`: PASS (44/44: lib 32, `ability_ast_depth_and_cost_bounds_tests` 2, `g140_oracle_ability_synthesizer_audit_tests` 3, `g140_oracle_ability_synthesizer_qa_tests` 3, `qa_full_catalog_oracle_coverage` 4)
- `python3 scripts/check_wall.py`: PASS (3421 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: pure ASCII across all 4 owned files and all 5 production `src/*.rs` files; zero forbidden paths, tokens, proof escapes, or attribution strings.
