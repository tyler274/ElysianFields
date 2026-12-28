# G140 Oracle Rule Compiler Audit (`ef-oracle-rule-compiler`)

Scope: Audit and harden `crates/ef-oracle-rule-compiler/src/` covering Oracle
tokenization DoS safety, keyword/UTF-8 slicing bounds, preallocation caps,
bytecode/fuel bounds, and pure-ASCII hygiene.

## Findings & Fixes

1. **Keyword parameter slicing corruption on repeated trailing periods & UTF-8 (`src/compiler.rs`)**
   - `try_compile_keyword_line` previously computed `param_start = clean.len().saturating_sub(rest.len())`
     using `trimmed = lower.trim_end_matches('.')`, then sliced `clean[param_start..]`. On
     inputs like `"Ward {2}.."` that dropped the opening `'{'` (producing `"2}"`), and risked
     invalid UTF-8 char-boundary slices under length-changing Unicode case folds.
   - Fix: Match the ASCII keyword prefix and trailing space directly on `clean_trimmed.as_bytes()`
     via `eq_ignore_ascii_case`, guaranteeing a valid UTF-8 boundary and preserving exact parameter
     text with zero `format!` allocation.

2. **Quadratic `O(n^2)` scan on unclosed `'{'` braces (`src/compiler.rs`)**
   - `tokenize_internal` called `line[i + 1..].find('}')` for every `'{'`, causing quadratic
     CPU work on inputs consisting of repeated unclosed `'{'` characters.
   - Fix: Cache `no_more_close_brace = true` once `find('}')` returns `None`, keeping tolerant
     tokenization strictly linear.

3. **Unbounded preallocation hint in `audit_catalog_chunks` (`src/audit.rs`)**
   - Capped `Vec::with_capacity(chunk_count.saturating_mul(chunk_size).min(65_536))` to avoid
     OOM abort on huge capacity hints.

4. **Pure-ASCII source cleanup (`src/ast.rs`, `src/compiler.rs`, `src/lib.rs`, `src/report.rs`)**
   - Replaced literal non-ASCII dashes, bullets, and minus glyphs in doc comments/code with
     ASCII or `\u{2014}` / `\u{2022}` escapes (identical runtime strings). All 7 `src/*.rs`
     files are now 100% pure ASCII.

## Verified Clean

- `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!` in `src/`.
- Both zero-escape Kani harnesses in `rule_bytecode_and_op_cap_bounds.rs` remain intact.
- No new duplicate hash helpers added.

## Verification

- Added `crates/ef-oracle-rule-compiler/tests/g140_oracle_rule_compiler_audit_tests.rs` (2 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
