# G140 Arena GUI State QA

Integration QA report for `crates/ef-arena-gui-state`, implemented in
`crates/ef-arena-gui-state/tests/g140_arena_gui_state_qa_tests.rs`.

## Scope

1. **Modal mutual-exclusion matrix**:
   - Exhaustively checks all `0..=255` bitmasks against
     `is_modal_mask_exclusive_pure` and all `6 x 6` ordered transitions across
     `GuiModalKind` variants via `transition_modal_exclusive_pure` and
     `GuiModalMutexState`.
2. **Bounded navigation history and focus-ring wraparound**:
   - Verifies `BoundedNavHistory::new` rejects zero and oversized caps, ignores
     no-op self-navigation, evicts oldest entries past `max_depth`, and unwinds
     in LIFO order with `go_back()`.
   - Verifies `focus_ring_step_pure` / `focus_ring_step_checked` reject empty
     rings, wrap cleanly forward and backward, stay within `0..item_count` at
     `usize::MAX`, and round-trip identically.
3. **GUI state transitions, inspector precedence, and queue caps**:
   - Drives `ArenaGuiState` from `MainMenu` to `MultiplayerLobby`, verifies pinned-over-
     hovered inspector precedence and `PressEscape` cleanup, and enforces
     `MAX_TOASTS` and `MAX_ACTION_LOG_ENTRIES` under repeated inputs.
4. **Showcase determinism and JSON round-trip**:
   - Confirms repeated `run_arena_gui_state_showcase()` outputs match identically
     and round-trip cleanly as pure-ASCII JSON.
