# G140 `ef-commander-live-session` Audit

Deep code, logic, hidden-info/seat/turn safety, and clean-room audit of `crates/ef-commander-live-session/src/`.

## Findings and Fixes

1. **`crates/ef-commander-live-session/src/session.rs`**
   - Moved `is_game_over()` and `PlayerEliminated` checks ahead of `UpdateLobbyRuleset` and `SubmitCustomDeck` (keeping `ChatEmote` permitted anytime) and gated both commands to `SessionPhase::Mulligan`, closing mid-game and post-game ruleset/deck mutation bypasses.
   - Replaced panicking map indexing (`self.engine.state.game.players[&pid]` in `snapshot_for` and `self.engine.state.game.players[&seat].mana_pool` in `handle_auto_tap_and_cast`) with `.get(...).ok_or(CommandRejectReason::UnknownSeat { ... })?`.
   - Clamped `config.max_log_entries` to `1..=MAX_LOG_ENTRIES_CAP` (`10_000`) in `handle_emote` and `push_log` to bound log/emote retention on deserialized configs.
   - Hardened `validate_custom_deck_against_policy` to reject blank/whitespace-only commander or card names and zero-quantity `main_deck` entries.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, 100% pure ASCII across all 7 `src/*.rs` files, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe` outside the deterministic `showcase.rs` report helper, `ef_core::digest::fnv1a_64` reuse (zero new duplicate hash/PRNG helpers), and both zero-escape `#[cfg(kani)]` harnesses in `priority_autopass_privacy_coord.rs` untouched.
- Added focused regression coverage in `crates/ef-commander-live-session/tests/g140_commander_live_session_audit_tests.rs`.
