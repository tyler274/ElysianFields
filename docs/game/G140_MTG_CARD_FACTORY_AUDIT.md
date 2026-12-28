# G140 Audit Report: `ef-mtg-card-factory`

## Scope
- Crate: `crates/ef-mtg-card-factory`
- Base commit: `d63d33ed`
- Files modified:
  - `crates/ef-mtg-card-factory/src/compiler.rs`
  - `crates/ef-mtg-card-factory/src/lib.rs`
  - `crates/ef-mtg-card-factory/tests/g140_mtg_card_factory_audit_tests.rs`
  - `docs/game/G140_MTG_CARD_FACTORY_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/worklist.rs`, `src/card_factory_stat_and_mana_bounds.rs`.

## Findings & Fixes

### 1. Rust comment injection and BiDi spoofing in `build_rust_stub_lines` (`src/compiler.rs`)
- **Severity**: Medium (generated-code injection / Trojan Source)
- `card_name`, `set_code`, `cr_joined`, and `outlier_reason` (which can include verbatim `FallbackClause` oracle text) were interpolated directly into `// Card: ...` and `// TODO(outlier): ...` lines. Newlines broke out of comment scope into executable Rust tokens, and BiDi override/isolate or control characters could spoof generated code.
- **Fix**: Added `sanitize_rust_comment` (converts `\r`, `\n`, `\t` to spaces and strips control plus BiDi/zero-width/BOM characters `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, `U+FEFF`) and applied it to all emitted comment fields.

### 2. Unbounded generated test identifier length (`src/compiler.rs`)
- **Severity**: Low (resource bound / identifier hygiene)
- `sanitize_ident` allocated and emitted unboundedly long identifiers for oversized card names.
- **Fix**: Added `MAX_TEST_IDENT_LEN = 96` and stopped appending once reached, trimming any trailing `_` and preserving `"unnamed"` fallback.

### 3. Non-ASCII literals in source files (`src/compiler.rs`, `src/lib.rs`)
- **Severity**: Low (clean-room hygiene)
- `src/compiler.rs` contained a literal `U+2013` en-dash in a doc comment (`CR 704.5m-p`), and `src/lib.rs` contained 9 literal `U+2014` em-dashes in showcase strings and one unit test.
- **Fix**: Replaced the doc-comment en-dash with ASCII `-` and escaped all 9 runtime em-dashes as `\u{2014}` so source files are strictly pure ASCII while runtime strings and batch hashes remain bit-identical.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- Zero production `.unwrap()`, `.expect()`, `panic!`, or byte-index string slicing across all 4 `src/*.rs` files.
- `src/card_factory_stat_and_mana_bounds.rs`: pure-integer checked mana-value sum, stat clamping, ID uniqueness, and both unconditional zero-escape `#[cfg(kani)]` harnesses intact (`CARD_FACTORY_BOUNDS_KANI_HARNESS_COUNT = 2`).
- `src/worklist.rs`: deterministic sorting by `(priority, card_name)` with complete fallbacks.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mtg-card-factory -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mtg-card-factory --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mtg-card-factory --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
