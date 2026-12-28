# Game Shell Panel & Focus Bounds

Module: `ef_game_shell::shell_panel_and_focus_bounds`

## Invariants

1. **Modal panel mutual exclusion (`<= 1` active overlay)**:
   - `ShellOverlayState` tracks `Settings`, `Pause`, `Glossary`, `Social`, and `RewardSummary` via `ALL_PANELS_MASK`.
   - `validate_panel_mask_pure` rejects unknown bits and multi-bit masks fail-closed.
   - `open_only_pure`, `close_all_pure`, and `toggle_panel_pure` always preserve `open_count() <= 1`.
2. **Focus-stack capacity bounds & exact push/pop symmetry**:
   - `clamp_focus_cap_pure` idempotently clamps stack caps into `1..=MAX_SHELL_FOCUS_DEPTH` (`32`).
   - `FocusStackState::{push_pure, pop_pure}` fail closed at cap/empty boundaries and satisfy `pop(push(s)) == Ok(s)`.
3. **Toast-queue cap clamping & admission conservation**:
   - `clamp_toast_queue_cap_pure` clamps queue limits into `1..=MAX_SHELL_TOAST_QUEUE_CAP` (`64`).
   - `admit_toasts_bounded_pure` guarantees `new_len <= eff_cap` and `admitted + dropped == incoming`.

## Verification

- Integration tests cover unknown/multi-panel masks, toggle transitions, focus push/pop symmetry, and bounded toast admission.
- `SHELL_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify mutual exclusion and focus/toast bounds.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
