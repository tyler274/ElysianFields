# G140 Audit: `ef-interactive-duel`

Scope: `crates/ef-interactive-duel/src/` (interactive session turn loop, legal-action menus, replay log determinism, `SaveProfileV1` bounds, reset safety, pure-ASCII diagnostics).

## Findings and Fixes

- `crates/ef-interactive-duel/src/interactive_turn_and_action_menu_bounds.rs`:
  - `BoundedReplayLog::append`: guarded against `self.cap == 0` (reachable via public field mutation or deserialization) so `drain(0..1)` cannot panic on an empty slice.
- `crates/ef-interactive-duel/src/modes.rs`:
  1. `apply_roguelike_action("pick_draft:")` and `("skip_draft")`: checked `choice_idx >= offer.choices.len()` and restored `*pending_offer = Some(offer)` whenever `apply_draft_pick` returns `Err`, preventing silent loss of the active draft offer.
  2. `apply_roguelike_action("clear_node")`: switched `(*player_life - 2).max(1)` to `player_life.saturating_sub(2).max(1)`.
  3. `ModeRuntime::turn_number`: switched `+ 1` on `map.completed_layers` and `replayed_acts.len()` to `.saturating_add(1)` with `unwrap_or(u32::MAX)`.
- Verification notes:
  - All 4 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]`, zero floating-point math, and intact zero-escape `#[cfg(kani)]` harnesses in `interactive_turn_and_action_menu_bounds.rs`.
- Regression tests added in `crates/ef-interactive-duel/tests/g140_interactive_duel_audit_tests.rs` (3 tests).
