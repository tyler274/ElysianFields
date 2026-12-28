# Arena GUI State: Screen Transition & Focus Bounds

Pure-integer bounds for navigation history stack depth, modal overlay mutual
exclusion, and deterministic keyboard focus-ring wraparound in
`crates/ef-arena-gui-state/src/gui_screen_transition_and_focus_bounds.rs`.

## Components

- **Bounded navigation history (`BoundedNavHistory`, `bounded_push_len_pure`)**:
  Enforces `1..=MAX_NAV_HISTORY_CAP` (`32`, default `16`), ignores no-op
  same-screen transitions, and evicts the oldest entry on overflow so
  `back_stack.len() <= max_depth` always holds. Reuses `ArenaScreen`.
- **Modal mutual exclusion (`GuiModalKind`, `GuiModalMutexState`, `is_modal_mask_exclusive_pure`, `transition_modal_exclusive_pure`)**:
  Encodes active modals in a 5-bit mask (`VALID_MODAL_MASK = 0b1_1111`) and
  guarantees at most one active modal bit after every transition.
- **Keyboard focus-ring wraparound (`focus_ring_step_pure`, `focus_ring_step_checked`)**:
  Returns `None` / `ZeroFocusItems` on empty rings and always yields an
  in-bounds index `0..item_count` with overflow-safe forward/backward wrap.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_focus_ring_wraparound_in_bounds`
- `proof_modal_mutual_exclusion_and_history_cap`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-arena-gui-state -- --check`
- `cargo clippy -p ef-arena-gui-state --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-arena-gui-state --offline --locked -j 2`
- `cargo test -p ef-arena-gui-state --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
