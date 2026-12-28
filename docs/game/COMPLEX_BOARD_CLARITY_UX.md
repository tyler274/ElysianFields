# Complex Board Clarity UX (`ef-arena-table-ux`)

Module: `crates/ef-arena-table-ux/src/complex_board_clarity_ux.rs`
Tests: `crates/ef-arena-table-ux/tests/complex_board_clarity_ux_tests.rs`

Pure-integer, zero-Bevy (default features `[]`), `#![forbid(unsafe_code)]`,
`wasm32`-clean clarity rules for crowded 4-player Commander tabletop boards.

## Clarity Rules

1. **Token-Stack Collapse (`TOKEN_COLLAPSE_THRESHOLD = 10`)**:
   - Identical tokens grouped by `group_id` collapse into a single badged stack
     (`visual_slots == 1`) once `total_tokens >= 10`, preserving exact token
     counts and reusing `clustering::format_count_badge`.
2. **Non-Overlapping 4-Seat Arrow Lanes (`MAX_ARROW_LANES = 16`)**:
   - Reserves `4` dedicated lanes per seat (`seat * 4 + slot`), guaranteeing
     strict cross-seat lane disjointness across all 4 seats even when a single
     seat wraps beyond 4 simultaneous arrows.
3. **Stack Overflow Folding (`STACK_FOLD_THRESHOLD = 8`)**:
   - Deep stacks fold middle entries while always keeping the bottom origin
     entry (`1`) and top resolving entries (`3`) visible, preserving
     `visible_bottom + hidden_middle + visible_top == total_items`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT == 2`):

1. `verify_token_collapse_and_arrow_lane_disjointness`
2. `verify_stack_fold_conservation_and_anchors`
