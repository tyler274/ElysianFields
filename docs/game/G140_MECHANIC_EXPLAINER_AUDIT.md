# G140 Audit Report: `ef-mechanic-explainer`

## Scope
- Crate: `crates/ef-mechanic-explainer`
- Base commit: `cdd99833`
- Files modified:
  - `crates/ef-mechanic-explainer/src/explainer.rs`
  - `crates/ef-mechanic-explainer/src/ascii_fallback.rs`
  - `crates/ef-mechanic-explainer/src/catalog.rs`
  - `crates/ef-mechanic-explainer/src/interactions.rs`
  - `crates/ef-mechanic-explainer/src/rejections.rs`
  - `crates/ef-mechanic-explainer/src/showcase.rs`
  - `crates/ef-mechanic-explainer/tests/g140_mechanic_explainer_audit_tests.rs`
  - `docs/game/G140_MECHANIC_EXPLAINER_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/lib.rs`, `src/types.rs`, `src/nested_commander_explainer.rs`, `src/tooltip_depth_and_cr_citation_bounds.rs`.

## Findings & Fixes

### 1. ASCII control-char and BiDi-override gaps in tooltip sanitizer (`src/ascii_fallback.rs`)
- **Severity**: Medium (terminal/UI control & spoofing hygiene)
- `push_sanitized_ascii` passed all ASCII control bytes (including ESC `\x1B`, NUL `\x00`, BEL `\x07`, DEL `\x7F`) straight through, and mapped Unicode BiDi override/isolate characters (`U+202A..=U+202E`, `U+2066..=U+2069`) to `'?'` instead of stripping them.
- **Fix**: Preserved printable ASCII (`0x20..=0x7E`), `\n`, and `\t` while stripping other ASCII control bytes; extended the zero-width strip range to `\u{200B}..=\u{200F}`, `\u{202A}..=\u{202E}`, `\u{2066}..=\u{2069}`, and `\u{FEFF}`.

### 2. Multi-byte-safe advancement in `find_word_boundary` (`src/explainer.rs`)
- **Severity**: Low-Medium (panic hardening)
- `find_word_boundary` advanced `start = pos + 1`, which would panic on a mid-codepoint byte index if a multi-byte needle were matched.
- **Fix**: Advanced by `haystack[pos..].chars().next().map_or(1, char::len_utf8)`.

### 3. Non-ASCII literals in `crates/` source (`src/{catalog,interactions,rejections,showcase}.rs`)
- **Severity**: Clean-room hygiene
- Escaped 73 literal `U+00A7` / `U+2014` / `U+2212` bytes inside Rust string literals as `\u{00A7}` / `\u{2014}` / `\u{2212}`, preserving bit-identical runtime strings and catalog digests while making all 10 `src/*.rs` files strictly pure ASCII.

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- Zero production `.unwrap()`, `.expect()`, or `panic!` across all `src/*.rs`.
- Reuses `ef_core::digest::fnv1a_64` (zero duplicate hash/PRNG helpers).
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (2 in `src/tooltip_depth_and_cr_citation_bounds.rs`, 2 in `src/nested_commander_explainer.rs`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mechanic-explainer -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mechanic-explainer --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mechanic-explainer --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
