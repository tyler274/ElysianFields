# G140 Audit Report: `ef-mtg-full-rules-audit`

## Scope
- Crate: `crates/ef-mtg-full-rules-audit`
- Base commit: `64ac64cc`
- Files modified:
  - `crates/ef-mtg-full-rules-audit/src/audit_rule_coverage_and_pass_bounds.rs`
  - `crates/ef-mtg-full-rules-audit/src/lib.rs`
  - `crates/ef-mtg-full-rules-audit/src/layers_and_replacements.rs`
  - `crates/ef-mtg-full-rules-audit/src/fixtures.rs`
  - `crates/ef-mtg-full-rules-audit/tests/g140_mtg_full_rules_audit_audit_tests.rs`
  - `docs/game/G140_MTG_FULL_RULES_AUDIT_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/subgames.rs`.

## Findings & Fixes

### 1. False-negative report validation in `validate_fixture_suite_coverage` (`src/audit_rule_coverage_and_pass_bounds.rs`)
- **Severity**: Medium (audit integrity / fail-closed validation)
- `validate_fixture_suite_coverage` previously trusted the summary fields `total_fixtures` and `passed_fixtures` without checking `report.fixtures` or `report.all_passed`, allowing a tampered or inconsistent deserialized `FixtureSuiteReport` to pass with `(10_000, 10_000)` bps even when fixtures were missing or had `passed == false`.
- **Fix**: Converted counts via `u64::try_from`, verified `report.fixtures.len() == report.total_fixtures` and the counted passing entries match `report.passed_fixtures`, rejected `passed > total` explicitly, and verified `report.all_passed` before returning `Ok`. Both zero-escape `#[cfg(kani)]` harnesses remain intact.

### 2. Non-ASCII comment glyphs across source files (`src/lib.rs`, `src/layers_and_replacements.rs`, `src/fixtures.rs`)
- **Severity**: Low (clean-room hygiene)
- Found 42 non-ASCII comment/doc glyphs (`U+2013` en-dashes and 2 `U+2192` arrows) across `lib.rs` (5), `layers_and_replacements.rs` (10), and `fixtures.rs` (27).
- **Fix**: Replaced with ASCII `-` and `->`. No runtime strings were altered, preserving bit-identical fixture and suite checksums.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
- Zero production `.unwrap()`, `.expect()`, or `panic!` across all 5 `src/*.rs` files.
- `src/subgames.rs`: strict depth caps, commander-zone/tax isolation across subgames, and CR 104.4b loop guard (`max_steps == 0` safe) verified clean.
- Both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/audit_rule_coverage_and_pass_bounds.rs` remain intact (`RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT = 2`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mtg-full-rules-audit -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mtg-full-rules-audit --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mtg-full-rules-audit --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
