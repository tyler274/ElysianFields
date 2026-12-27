# G140 Audit: `ef-spectator-broadcast-ui`

Scope: `crates/ef-spectator-broadcast-ui/src/` (delay enforcement, hidden-info redaction, overflow/bounds, non-finite float guards, `B0004` UI hygiene, pure-ASCII diagnostics).

## Findings and Fixes

- `crates/ef-spectator-broadcast-ui/src/overlay.rs`:
  1. `BroadcastFrame::exposes_card_name`: returned `true` for empty `card_name` whenever `stack_highlight` was `Some(...)` due to `str::contains("")`; now fails closed with `false` when `card_name.is_empty()`.
  2. `DelayedCasterFeed::push_snapshot`: replaced `self.spectator_feed.delay_ticks() as usize + 2` with `.saturating_add(2)` to avoid 32-bit (`wasm32`) overflow panic when `delay_ticks >= u32::MAX - 1`.
- `crates/ef-spectator-broadcast-ui/src/moments.rs`:
  - Added `MomentReelError::EmptyBookmarkId` and rejected empty/whitespace-only `bookmark_id` values in `BroadcastClipReel::pin_moment`.
- `crates/ef-spectator-broadcast-ui/src/commander_broadcast_overlay.rs`:
  - Extended `contains_ticker_spoiler` bidi reversal detection to include `U+202B` (RLE) alongside `U+202E` (RLO) and `U+2067` (RLI).
- Verification notes:
  - All 7 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]`, zero floating-point math in default features, and intact zero-escape `#[cfg(kani)]` harnesses in `anti_snipe_and_caster_guard.rs` and `commander_broadcast_overlay.rs`.
  - `bevy_plugin.rs` (behind opt-in `bevy-plugin` feature) spawns all UI children (`BroadcastHeaderText`, `BroadcastSeatRow`, `BroadcastClipRow`) with `Text` (requiring `Node`) under `SpectatorBroadcastRoot` (`Node`), and was left untouched.
- Regression tests added in `crates/ef-spectator-broadcast-ui/tests/g140_spectator_broadcast_ui_audit_tests.rs` (4 tests).
