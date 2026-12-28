# G140 Audit: `ef-recursive-subgame-engine`

- **Crate**: `crates/ef-recursive-subgame-engine`
- **Branch**: `feat/g140-recursive-subgame-engine-audit`
- **Scope**: `src/` hardening + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **JSON substring spoofing in `register_sideboard_card` (`src/stack.rs`)**:
   - Suspended-parent ownership check previously searched `parent_snapshot_json` via `.contains(&format!("\"player\":{}", card.owner.0))`, allowing `PlayerId(1)` to falsely match `"player":10`.
   - Replaced substring matching with deserialized `DepthScope::players.contains_key(&card.owner)` lookup.

2. **Snapshot depth-invariant validation & belt-and-suspenders cap (`src/stack.rs`)**:
   - `from_snapshot_json` now rejects snapshots where `suspended_parents.len() > MAX_SUBGAME_DEPTH` or `active.depth != suspended_parents.len()` fail-closed.
   - `enter_subgame` now also checks `self.suspended_parents.len() >= MAX_SUBGAME_DEPTH`.

3. **Saturating object count (`src/types.rs`)**:
   - Switched `PlayerZones::total_objects` additions to `.saturating_add(...)`.

4. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - All 7 `src/*.rs` files are strictly pure ASCII with zero production `unwrap()` / `expect()` / `panic!` calls and zero forbidden spoiler tokens or absolute paths.
   - Existing `SplitMix64` re-exported from `ef_core::prng`; zero new local hash helpers.
   - Both unconditional zero-escape `#[cfg(kani)]` harnesses in `subgame_depth_and_stack_bounds.rs` remain untouched.

## Verification

Added `crates/ef-recursive-subgame-engine/tests/g140_recursive_subgame_engine_audit_tests.rs` (3 tests) covering exact sideboard owner matching against prefix IDs, tampered snapshot depth mismatch rejection, and extreme `i32::MAX`/`i32::MIN` life-penalty arithmetic.
