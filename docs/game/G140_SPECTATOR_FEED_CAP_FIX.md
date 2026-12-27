# G140 Spectator Feed Capacity Cap Fix

Scope: `crates/ef-commander-lobby` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Root Cause

`SpectatorFeed::new(delay_ticks)` pre-allocated `VecDeque::with_capacity(delay_ticks as usize + 2)` and `push_frame` bounded `self.buffer.len()` using `self.delay_ticks as usize + 2` with no upper cap. An untrusted `delay_ticks` near `u32::MAX` could trigger huge allocations on 64-bit hosts or `usize` overflow on 32-bit `wasm32`.

## Fix

- Added `pub const MAX_SPECTATOR_FEED_CAP: usize = 4_096;` (re-exported from `ef-commander-lobby`) and `bounded_feed_capacity(delay_ticks)` using `(delay_ticks as usize).saturating_add(2).min(MAX_SPECTATOR_FEED_CAP)` in `crates/ef-commander-lobby/src/redaction.rs`.
- Applied `bounded_feed_capacity` in both `SpectatorFeed::new` and `SpectatorFeed::push_frame` while keeping exact timestamp delay comparisons fail-closed (`current_tick >= frame.tick && current_tick - frame.tick >= u64::from(self.delay_ticks)`).
- Added regression checks in `crates/ef-commander-lobby/tests/g140_lobby_privacy_audit_tests.rs` verifying `u32::MAX` delay safety, `u64::MAX` tick safety, and exact `MAX_SPECTATOR_FEED_CAP` buffer capping.
