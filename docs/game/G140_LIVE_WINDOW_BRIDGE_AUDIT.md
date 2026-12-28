# G140 Audit: `ef-live-window-bridge`

- **Crate**: `crates/ef-live-window-bridge`
- **Branch**: `feat/g140-live-window-bridge-audit`
- **Scope**: `src/` hardening + pure-ASCII cleanup + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Unbounded `BridgeInputQueue` and unclamped `BridgeIntentQueue` (`src/dto.rs`)**:
   - `BridgeInputQueue::push` previously accepted unbounded raw events with no capacity cap, risking heap growth and frame stalls under input bursts.
   - Added `capacity: usize` (defaulting to `MAX_EVENT_QUEUE_CAPACITY = 4_096`), `dropped_count: u64`, `with_capacity`, `capacity()`, and `dropped_count()`. When full, non-skip events are dropped and counted; `BridgeInputEvent::InstantSkip` evicts the oldest queued event so the `0 ms` instant-skip guarantee cannot be starved.
   - `BridgeIntentQueue::new(max_retained)` previously clamped only the lower bound (`max(1)`). It now clamps via `clamp_event_queue_capacity_pure(max_retained)` and exposes `max_retained()`.

2. **Non-finite float hazards and inverted hitboxes (`src/input.rs`, `src/dto.rs`, `src/plugin.rs`)**:
   - `BridgeInputRouter::route_pointer` previously emitted `PointerHover`, `PointerClick`, and `CameraScroll` intents with raw `NaN` / `Infinity` values. Non-finite `Move` and `Wheel` deltas are now dropped cleanly (`None`), while non-finite `Click` events miss every hitbox (`hit_action_index: None`) and sanitize emitted coordinates to finite `0.0` (preserving existing QA click contract).
   - `PointerActionHitbox::contains` now also validates finite rectangle bounds and `min_x <= max_x && min_y <= max_y`.
   - `sync_bridge_clarity_to_tabletop` now recovers non-finite `ClarityTransitionState::progress` values to `0.01`.

3. **Focus-index overflow / out-of-bounds wraparound (`src/input.rs`)**:
   - In `apply_shell_command` (`ShellCommand::Navigate`), `frame.focused_action_index + 1` could overflow on tampered deserialized indices (`usize::MAX`), and `Up`/`Left` left out-of-range indices above `len`. Normalized `current = frame.focused_action_index.min(len - 1)` before stepping and switched forward wrap to `saturating_add(1) >= len`.

4. **AccessKit minor hardening (`src/a11y.rs`)**:
   - Used `HUD_ACTION_NODE_BASE.saturating_add(index as u64)` in `action_node_id`.
   - Fixed `node_summaries` / `nodes` initial capacity to `5_usize.saturating_add(...)` to match the 5 fixed root/HUD nodes.

5. **Non-ASCII cleanup (`src/dto.rs`, `src/session_adapter.rs`)**:
   - Replaced `U+2013` en dash in `dto.rs` doc comment and `U+2014` em dashes in `session_adapter.rs` detail/status strings with pure ASCII `-` / ` - `.

6. **Preserved invariants**:
   - `#![forbid(unsafe_code)]` verified in every `src/*.rs` file.
   - `src/event_queue_and_resize_bounds.rs` and both unconditional zero-escape `#[cfg(kani)]` harnesses remain untouched.
   - Existing `compute_report_digest` FNV-1a helper in `src/lib.rs` left untouched so DRY ratchet counts remain flat.

## Verification

Added `crates/ef-live-window-bridge/tests/g140_live_window_bridge_audit_tests.rs` (5 tests) covering bounded input/intent queues, `InstantSkip` starvation protection, non-finite pointer/hitbox rejection, tampered focus index wraparound, `NaN` clarity recovery, and pure-ASCII / spoiler-safe labels and adapted session frames across all 6 modes.
