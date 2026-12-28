# G140 Deep Audit: `ef-layer-dependency-solver`

Scope: all 8 source files under `crates/ef-layer-dependency-solver/src/` (`lib.rs`, `error.rs`, `types.rs`, `dependency.rs`, `solver.rs`, `fixtures.rs`, `report.rs`, `layer_timestamp_and_cycle_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Bounded Depth Against Stack Overflow (`src/types.rs`, `src/dependency.rs`, `src/solver.rs`)**:
   - Added `MAX_FILTER_DEPTH = 64` in `ObjectFilter::matches` (via `matches_bounded`) so deeply nested `Not`/`And`/`Or` filters fail closed (`false`) instead of overflowing the stack.
   - Converted `unwrap_conditional` (`src/dependency.rs`), `resolve_conditional` (`src/solver.rs`), and `apply_operation_non_object` (`src/solver.rs`) to iterative loops capped at `MAX_CONDITIONAL_DEPTH = 64`.

2. **Checked Indexing & Validation (`src/dependency.rs`, `src/solver.rs`)**:
   - Replaced direct map/slice indexing in `pick_next_effect` and `tarjan_sccs` (`src/dependency.rs`) with `.first()` and `.get()`/`.get_mut()`.
   - Updated `validate_inputs` (`src/solver.rs`) to catch duplicate inner `GameObject::object_id` values even when `board.objects` map keys differ (e.g., tampered deserialized boards).

3. **Exact `i64` Stat Counter Math (`src/solver.rs`)**:
   - Fixed `apply_stat_counters_to_object` to subtract `i64::from(plus) - i64::from(minus)` before clamping to `[i32::MIN, i32::MAX]`, eliminating premature `i32::MAX` saturation when both counter kinds exceed `i32::MAX`.

4. **Pure-ASCII Source Cleanup (`src/lib.rs`, `src/types.rs`, `src/solver.rs`, `src/fixtures.rs`)**:
   - Replaced all non-ASCII doc/comment glyphs (`U+2013`, `U+2014`, `U+2192`) with pure ASCII equivalents (`-`, `->`). All 8 `src/*.rs` files are now 100% pure ASCII.
   - Verified `#![forbid(unsafe_code)]` at crate root and both zero-escape `#[cfg(kani)]` harnesses in `src/layer_timestamp_and_cycle_bounds.rs` untouched.

## Regression Tests Added

`crates/ef-layer-dependency-solver/tests/g140_layer_dependency_solver_audit_tests.rs` (3 tests):
- `deeply_nested_filter_and_conditional_operations_do_not_overflow_stack`
- `validate_inputs_rejects_mismatched_object_id_duplicate_values`
- `stat_counter_delta_computes_exact_difference_in_i64`
