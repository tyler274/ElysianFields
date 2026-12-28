# G140 Audit Report: `ef-qa-corpus-extended`

## Scope
- Crate: `crates/ef-qa-corpus-extended`
- Base commit: `e68d4426`
- Files modified:
  - `crates/ef-qa-corpus-extended/src/scorecard.rs`
  - `crates/ef-qa-corpus-extended/src/soak.rs`
  - `crates/ef-qa-corpus-extended/src/complex_board_state_qa.rs`
  - `crates/ef-qa-corpus-extended/tests/g140_qa_corpus_extended_audit_tests.rs`
  - `docs/game/G140_QA_CORPUS_EXTENDED_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/lib.rs`.

## Findings & Fixes

### 1. Zero-check and duplicate-axis handling in `compute_release_readiness_scorecard` (`src/scorecard.rs`)
- **Severity**: Medium (fail-closed scorecard integrity)
- `compute_release_readiness_scorecard` accepted any axis entry with `passed == true && violations == 0` even when `checks_run == 0`, and did not explicitly record duplicate `SoakAxisKind` entries.
- **Fix**: Added a `BTreeSet<SoakAxisKind>` duplicate detector and rejected any axis with `checks_run == 0` as a blocking issue (without counting it toward `verified_passed`).

### 2. Saturating counter arithmetic (`src/soak.rs`, `src/complex_board_state_qa.rs`)
- **Severity**: Low (overflow hygiene)
- Replaced `.sum()` for `total_violations` in `run_extended_qa_soak` with `.fold(0usize, usize::saturating_add)`.
- Switched token/stack count additions in `run_scenario_a_token_swarm_wipe` and `run_scenario_b_deep_12_item_lifo_stack` to `saturating_add`, and replaced `graveyard_ceased_ids.len() as u64` with `u64::try_from(...).unwrap_or(u64::MAX)`.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- All 4 `src/*.rs` files were already strictly pure ASCII with zero production `.unwrap()`, `.expect()`, or `panic!`.
- Both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/complex_board_state_qa.rs` remain intact.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-qa-corpus-extended -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-qa-corpus-extended --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-qa-corpus-extended --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
