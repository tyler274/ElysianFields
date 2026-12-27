# G140.404 Audit: `ef-commander-deck-compiler`

## Scope
- Crate: `crates/ef-commander-deck-compiler/src/`
- Branch: `feat/g140-commander-deck-compiler-audit`
- Files updated:
  - `crates/ef-commander-deck-compiler/src/compiler.rs`
  - `crates/ef-commander-deck-compiler/src/types.rs`
  - `crates/ef-commander-deck-compiler/src/resolver.rs`
  - `crates/ef-commander-deck-compiler/src/staples.rs`
  - `crates/ef-commander-deck-compiler/src/lib.rs`
- Tests added:
  - `crates/ef-commander-deck-compiler/tests/g140_commander_deck_compiler_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs`
  - Both zero-escape `#[cfg(kani)]` harnesses in `src/partner_ci_and_basic_land_bounds.rs` untouched
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Unbounded card-quantity expansion OOM (`src/compiler.rs`, `src/types.rs`, `src/lib.rs`)**
   - `resolve_section` expanded `entry.quantity` directly into `Vec<CompiledCardSpec>` with no cap, allowing a `u32::MAX` line quantity or massive section sum to trigger OOM abort.
   - Added and re-exported `MAX_CARD_QUANTITY_PER_LINE = 250` and `MAX_TOTAL_COMPILED_CARDS = 512`, enforced in both `parse_basic_lines` and `compile_commander_deck`.
   - Switched `CompilerDeckInput::commander_plus_mainboard_count` to `.fold(0_usize, |acc, c| acc.saturating_add(c.quantity as usize))`.
2. **Oversized fuzzy Levenshtein query guard (`src/resolver.rs`)**
   - `CardCatalogResolver::did_you_mean` now returns early for normalized queries longer than `256` characters, bounding DP work while preserving all real card names.
3. **Pure-ASCII compliance (`src/types.rs`, `src/resolver.rs`, `src/staples.rs`)**
   - Replaced literal non-ASCII characters (`U+2014` em-dash, accented match arms in `fold_accents`, and 4 accented staple names) with `\u{...}` escapes so runtime matching and display strings remain bit-identical while all 6 `src/*.rs` files are strictly pure ASCII.
