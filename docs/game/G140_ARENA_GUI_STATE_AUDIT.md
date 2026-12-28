# G140.385 Audit: `ef-arena-gui-state`

## Scope
- Crate: `crates/ef-arena-gui-state/src/`
- Branch: `feat/g140-arena-gui-state-audit`
- Files updated:
  - `crates/ef-arena-gui-state/src/state.rs`
  - `crates/ef-arena-gui-state/src/view.rs`
  - `crates/ef-arena-gui-state/src/showcase.rs`
  - `crates/ef-arena-gui-state/src/gui_screen_transition_and_focus_bounds.rs`
  - `crates/ef-arena-gui-state/src/lib.rs`
- Tests added:
  - `crates/ef-arena-gui-state/tests/g140_arena_gui_state_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs`
  - Both zero-escape `#[cfg(kani)]` harnesses in `src/gui_screen_transition_and_focus_bounds.rs` untouched
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Unbounded token-cluster expansion OOM (`src/state.rs`, `src/lib.rs`)**
   - `token_cluster_badges` expanded `0..cluster.count` directly, allowing a deserialized `u32::MAX` cluster count to attempt allocating billions of `GuiCardView` structs.
   - Added and re-exported `MAX_EXPANDED_TOKEN_BADGES = 4_096` and clamped expanded badge count (preserving the exact `cluster.count` in collapsed summary badges).
2. **Duplicate target-list deadlock and duplicate mulligan bottom-card bypass (`src/state.rs`, `src/view.rs`)**
   - `BeginTargetMode` and `handle_play_spell` checked `valid_target_ids.len() < required_targets` without deduplicating, allowing duplicate target IDs to trap the UI in target mode permanently. Now deduplicates while preserving order.
   - `MulliganView::can_confirm_keep` accepted duplicate `selected_bottom_ids` when lengths matched `bottom_required`. Now enforces distinct card IDs.
3. **Rematch state reset, empty catalog `% 0` guard, and zero-cap nav guard (`src/state.rs`, `src/gui_screen_transition_and_focus_bounds.rs`)**
   - `ClickRematch` now clears `table`, `mulligan`, `inspector`, and `expanded_token_clusters`.
   - `handle_play_solo` and `handle_add_bot` guard against empty `deck_catalog` before computing modulo.
   - `BoundedNavHistory::navigate_to` returns early if a deserialized instance has `max_depth == 0`, preserving `back_stack.len() <= max_depth`.
4. **Pure-ASCII clean-room compliance (`src/showcase.rs`)**
   - Replaced 5 literal `U+2014` em-dashes with ASCII `-`. All 6 `src/*.rs` files are now strictly pure ASCII.
