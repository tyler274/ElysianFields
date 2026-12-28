# G140 Deep Audit: `ef-playable-shell`

## Scope
Deep code, logic, security, arithmetic, determinism, and clean-room audit of all 5 source files under `crates/ef-playable-shell/src/`.

## Findings and Fixes

1. **`src/launcher.rs`** (Medium - overflow panic & unbounded growth):
   - `ShellCommand::Navigate` computed `(self.focused_index + 1) % len` directly, which could overflow on `usize::MAX` or stay out of bounds when navigating left from a tampered index. Normalized `let cur = self.focused_index % len;` before stepping.
   - `check_streaming_budget` switched `idx * 10` and `idx * 50` to `saturating_mul`.
   - Added `MAX_LAUNCH_HISTORY = 256` FIFO cap via `record_launch` across all 6 mode launchers to bound session history memory.

2. **`src/save_profile.rs`** (Medium - identifier sanitization):
   - `SaveProfileV1::validate_fields` now rejects `player_id` values longer than 128 bytes or containing control characters (`char::is_control`).

## Proof & Clean-Room Verification
- Crate root and submodules enforce `#![forbid(unsafe_code)]`.
- All 5 `src/*.rs` files are strictly pure ASCII.
- Both unconditional zero-escape proof harnesses in `src/live_settings_and_a11y_routing.rs` remain intact.
- Added regression tests in `crates/ef-playable-shell/tests/g140_playable_shell_audit_tests.rs`.
