# G140 ef-live-match-spectator-hud Deep Audit

## Scope

Deep code, logic, security, anti-snipe delay, fog-of-war redaction, and
clean-room audit of all 10 source files under
`crates/ef-live-match-spectator-hud/src/` (3,569 lines total):
- `src/lib.rs` (443 lines)
- `src/delay.rs` (283 lines)
- `src/delay_buffer_and_fow_projection.rs` (393 lines)
- `src/commander_fow_and_ticker.rs` (762 lines)
- `src/bookmarks.rs` (128 lines)
- `src/odds.rs` (221 lines)
- `src/sidebar.rs` (182 lines)
- `src/win_prob.rs` (188 lines)
- `src/showcase.rs` (325 lines)
- `src/bevy_plugin.rs` (644 lines, optional `bevy-plugin` feature)

Baseline checks:
- `#![forbid(unsafe_code)]` already present at crate root.
- Pure ASCII across all 10 `src/*.rs` files.
- Reuses `ef_core::digest::fnv1a_64` and `ef_core::spoiler_norm`.
- All 4 zero-escape `#[cfg(kani)]` harnesses (`delay_buffer_and_fow_projection.rs`: 2, `commander_fow_and_ticker.rs`: 2) left untouched.

## Findings and Fixes

1. **Stale `frame_index` bookmark jump after ring-buffer eviction (`src/lib.rs`)**:
   - `BroadcastSpectatorHud::add_bookmark` stored the ring buffer's positional `frame_index`, which shifts by 1 whenever `AntiSnipeRingBuffer::push` evicts the oldest frame. `jump_to_bookmark` subsequently resolved the wrong (newer) tick or failed to find a retained tick.
   - Fix: resolve bookmarks by authoritative `bm.tick` via `self.ring_buffer.get_tick(bm.tick, effective_mode)?`.

2. **Unbounded sparkline history in `BroadcastSpectatorHud::ingest_frame` (`src/lib.rs`)**:
   - `self.sparkline` grew indefinitely across long matches.
   - Fix: bound retention to `self.ring_buffer.capacity().max(1_024)` by draining oldest entries.

3. **Unchecked `u32` sums in odds ticker and sidebar aggregation (`src/odds.rs`, `src/sidebar.rs`)**:
   - `SeatZoneState::total_public_revealed`, `compute_top_deck_odds`, and `build_decklist_sidebar` summed duplicate/extreme decklist counts with unchecked `+=` / `.sum()`.
   - Fix: switch to `saturating_add` / saturating `fold`.

4. **Early exit in `hypergeometric_at_least_one_bps` (`src/odds.rs`)**:
   - Break out of the draw loop once `miss_scaled == 0` so huge draw horizons terminate immediately after reaching `10_000` bps.

## Non-Blocking Notes

- Optional `bevy-plugin` (`src/bevy_plugin.rs`): pointer hover observers bump `state.revision`, causing UI child despawn/respawn on hover. Left untouched to avoid rebuilding optional Bevy features.

## Tests Added

- `crates/ef-live-match-spectator-hud/tests/g140_live_match_spectator_hud_audit_tests.rs` (2 tests covering bookmark jump accuracy after ring eviction and saturating odds/sidebar aggregation at `u32::MAX`).
