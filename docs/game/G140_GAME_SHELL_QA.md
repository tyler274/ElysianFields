# G140.55 Headless Game Shell Panel Mutex, Focus Stack, and Toast Bounds QA

Integration QA suite in `crates/ef-game-shell/tests/g140_game_shell_qa_tests.rs` verifying exhaustive modal panel mutual exclusion, focus-stack push/pop symmetry at max depth, toast-queue conservation across extreme inputs, and headless Bevy `0.20.1` shell startup with pure-ASCII UI text sanitization (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Exhaustive panel mutex matrix** (`panel_mutex_exhaustive_bitmask_and_toggle_matrix_holds`): checks all `256` `u8` bitmasks against `validate_panel_mask_pure` and exercises every ordered pair across all 5 `ShellPanelSlot`s (`Settings`, `Pause`, `Glossary`, `Social`, `RewardSummary`).
2. **Focus stack and toast queue conservation** (`focus_stack_and_toast_queue_conservation_hold_at_extremes`): fills and unwinds `FocusStackState` at `MAX_SHELL_FOCUS_DEPTH`, checks full/empty fail-closed errors, and verifies `admitted + dropped == incoming` and `next_len <= eff_cap` across extreme `prior`/`incoming`/`cap` tuples.
3. **Headless shell boot and ASCII sanitizer** (`headless_shell_boot_and_ascii_sanitizer_invariants`): boots `build_headless_shell_app()`, verifies `GameModeState::ParlorCarHub`, asserts pure-ASCII `ActiveModeSummary` fields, and checks `sanitize_ascii_ui_text` scrubs non-ASCII punctuation cleanly.
