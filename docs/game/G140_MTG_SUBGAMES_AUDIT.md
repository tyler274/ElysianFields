# G140 Audit Report: `ef-mtg-subgames`

## Scope
- Crate: `crates/ef-mtg-subgames`
- Base commit: `788bc57d`
- Files modified:
  - `crates/ef-mtg-subgames/src/lib.rs`
  - `crates/ef-mtg-subgames/src/casting.rs`
  - `crates/ef-mtg-subgames/src/dependencies.rs`
  - `crates/ef-mtg-subgames/src/subgame.rs`
  - `crates/ef-mtg-subgames/src/subgame_stack_depth_and_return_bounds.rs`
  - `crates/ef-mtg-subgames/tests/g140_mtg_subgames_audit_tests.rs`
  - `docs/game/G140_MTG_SUBGAMES_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/boundary_and_cycle_guards.rs`, `src/replacement_dag.rs`.

## Findings & Fixes

### 1. Silent `u16` / `u8` truncation in `BoundedSubgameReturnStack` (`src/subgame_stack_depth_and_return_bounds.rs`)
- **Severity**: High (guard bypass / overflow truncation)
- `pop_and_restore` cast `after_cards.len() as u16`, allowing a slice of `65_536` cards to wrap to `0` and satisfy a `parent_card_count == 0` check in `try_pop_subgame_pure`.
- `depth()` cast `self.frames.len() as u8`, allowing a deserialized stack with `256` frames to report depth `0` and bypass `DepthLimitReached`.
- **Fix**: Replaced `after_cards.len() as u16` with `u16::try_from(after_cards.len())` returning `SubgameStackBoundsError::CardCountMismatch`, and replaced `self.frames.len() as u8` with `u8::try_from(self.frames.len()).unwrap_or(u8::MAX)`. Both zero-escape `#[cfg(kani)]` harnesses remain intact.

### 2. Phyrexian life clamp allowing overpayment above `i32::MAX` (`src/casting.rs`)
- **Severity**: Medium (rules/rollback integrity)
- `apply_payment_plan` clamped `life_cost` via `i32::try_from(life_cost).unwrap_or(i32::MAX)`. For an even `life_cost > i32::MAX` when `working_life == i32::MAX`, the guard passed while deducting only `i32::MAX` life and crediting `life_cost / 2` Phyrexian symbols.
- **Fix**: Failed closed with `CastRollbackError::InsufficientLife { life_cost, available: working_life }` when `i32::try_from(life_cost)` overflows.

### 3. Crate-root `#![forbid(unsafe_code)]`, saturating depth increment, and pure ASCII (`src/lib.rs`, `src/subgame.rs`, `src/casting.rs`, `src/dependencies.rs`)
- **Severity**: Low (hygiene)
- Promoted `#[forbid(unsafe_code)]` from one submodule to crate-root `#![forbid(unsafe_code)]` in `src/lib.rs`.
- Changed `current_depth + 1` to `current_depth.saturating_add(1)` in `src/subgame.rs`.
- Replaced 3 `U+2192` arrows in `src/casting.rs` doc comments with `->` and 1 `U+2013` en-dash in `src/dependencies.rs` doc comment with `-`.

## Invariants & Non-Findings
- All 5 unconditional zero-escape `#[cfg(kani)]` harnesses remain intact (`SUBGAME_GUARDS_KANI_HARNESS_COUNT = 3`, `SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT = 2`).
- `src/replacement_dag.rs`: exact search is strictly bounded by `EXACT_SEARCH_RULE_LIMIT = 8` with deterministic fallback; internal `HashMap` memoization is never iterated.
- `src/boundary_and_cycle_guards.rs`: strictly iterative Kahn topological sort, pure `BTreeMap`/`BTreeSet`, pure ASCII.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mtg-subgames -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mtg-subgames --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mtg-subgames --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
