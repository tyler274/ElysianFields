# G140.489 `ef-mtg-oracle` Audit Report

- **Branch**: `feat/g140-mtg-oracle-audit` (base `ddf43f6d`)
- **Crate**: `crates/ef-mtg-oracle` (`#![forbid(unsafe_code)]`, 6 source modules)
- **Scope**: `crates/ef-mtg-oracle/src/`, `crates/ef-mtg-oracle/tests/g140_mtg_oracle_audit_tests.rs`, `docs/game/G140_MTG_ORACLE_AUDIT.md`

## Findings & Fixes

1. **Unbounded JSON input in `ingest_atomic_cards_json`** (`src/compiler.rs`, `src/lib.rs`)
   - `ingest_atomic_cards_json` passed arbitrary raw JSON directly to `serde_json::from_str`.
   - Added `MAX_ATOMIC_CARDS_JSON_BYTES = 64 * 1024 * 1024` (re-exported from `lib.rs`) and `OracleError::PayloadTooLarge { bytes, max }`, failing closed before deserialization allocates.
2. **Missing crate-root `#![forbid(unsafe_code)]`** (`src/lib.rs`)
   - Previously only `oracle_cost_and_trigger_parser_bounds.rs` declared `#![forbid(unsafe_code)]`. Added crate-root `#![forbid(unsafe_code)]` to `src/lib.rs`.
3. **Allocation churn and unchecked depth increment in `compiler.rs`** (`src/compiler.rs`)
   - Replaced `trimmed.starts_with(&format!("{kw} "))` inside `is_keyword_clause` with zero-allocation `trimmed.strip_prefix(kw).is_some_and(|rest| rest.starts_with(' '))`.
   - Switched `strip_reminder_text` parenthesis nesting increment to `depth.saturating_add(1)`.
4. **Pure-ASCII source cleanup across `src/`** (`src/compiler.rs`, `src/layouts.rs`, `src/showcase_cards.rs`)
   - Replaced non-ASCII doc/line-comment glyphs (`U+2014`, `U+2022`) with ASCII `-`/`*`.
   - Escaped all runtime string/char literals (`U+2014` -> `\u{2014}`, `U+2022` -> `\u{2022}`, `U+2212` -> `\u{2212}`) in `compiler.rs` and `showcase_cards.rs` so all 6 `src/*.rs` modules are 100% pure ASCII while preserving bit-identical runtime strings and catalog entries.
5. **Regression tests added** (`tests/g140_mtg_oracle_audit_tests.rs`)
   - `ingest_atomic_cards_json_rejects_oversized_payload_before_parsing`: verifies payload exceeding `MAX_ATOMIC_CARDS_JSON_BYTES` returns `OracleError::PayloadTooLarge`.
   - `compile_oracle_text_preserves_unicode_modal_saga_loyalty_and_nested_parens`: confirms escaped `\u{2014}`/`\u{2022}`/`\u{2212}` modal/Saga/loyalty handling, keyword matching, unmatched parens, and `wild_showcase_catalog` Unicode preservation across all 26 cards.
   - `bounded_mana_cost_and_oracle_keyword_parsers_enforce_all_caps`: checks all mana-cost caps (bytes, tokens, generic, X, hybrid, Phyrexian, unbalanced braces) plus BiDi control char, unbalanced delimiter, and keyword parameter ceiling rejections.

## Checked & Clean

- Zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero production `.unwrap()`/`.expect()`/`panic!` across all 6 `src/*.rs` modules.
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (`verify_mana_cost_envelope_and_pip_values`, `verify_trigger_mask_injective_and_bounded`, `proof_oracle_text_limits_exact`, `proof_keyword_param_bound_exact`; zero proof assumption escapes).
- Zero `Cargo.toml`/`Cargo.lock` edits, zero spoiler tokens, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-mtg-oracle -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-oracle --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-mtg-oracle --lib --tests --offline --locked`: PASS (`20/20`: `0` unit, `3` `g140_mtg_oracle_audit_tests`, `4` `g140_mtg_oracle_qa_tests`, `2` `oracle_cost_and_trigger_parser_bounds_tests`, `2` `oracle_text_bounds_and_keywords_tests`, `9` `universal_oracle`)
- `python3 scripts/check_wall.py`: PASS (`3433` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
