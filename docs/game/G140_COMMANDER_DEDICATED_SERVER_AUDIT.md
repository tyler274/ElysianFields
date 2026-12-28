# G140 `ef-commander-dedicated-server` Audit

Deep code, logic, security, hidden-info, and clean-room audit of `crates/ef-commander-dedicated-server/src/`.

## Findings and Fixes

1. **`crates/ef-commander-dedicated-server/src/server.rs`**
   - Added `MAX_ACCEPTS_PER_TICK = 16` in `ReactorState::accept_pending` so TCP accept-burst floods cannot starve `service_clients()`, `tick_rooms()`, or graceful shutdown.
2. **`crates/ef-commander-dedicated-server/src/admission_gate.rs`**
   - Length-prefixed each normalized ban and unban entry in `compute_admission_banlist_hash` instead of relying on `\n` delimiters, preventing newline-injection hash collisions (`"alpha\nbeta"` vs `["alpha", "beta"]`).
3. **`crates/ef-commander-dedicated-server/src/replay.rs`**
   - Added `MAX_REPLAY_BYTES = 16 * 1024 * 1024` and enforced it at the top of `verify_efreplay_jsonl` before per-line JSON parsing so a single oversized line cannot bypass `MAX_REPLAY_LINES`.
   - Switched `expected_seq - 1` to `expected_seq.saturating_sub(1)`.
4. **`crates/ef-commander-dedicated-server/src/room.rs`**
   - Switched `yield_counts` and `auto_pass_counts` increments inside `RoomState::tick` to `saturating_add(1)`.

## Deferred Follow-Up

- In `src/server.rs` (`RequestReplay`), spectators are already blocked from mid-game replay exports, while seated players can still request a mid-game replay (used by existing integration coverage in `tests/qa_full_multiplayer_commander.rs`). Follow-up: decide whether to redact `header.seed` / opponent `header.custom_decks` or restrict mid-game `RequestReplay` to post-game across all client roles.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, 100% pure ASCII across all 12 `src/*.rs` files, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe`, `ef_core::digest::{fnv1a_64, sha256}` reuse, and both zero-escape `#[cfg(kani)]` harnesses in `admission_gate.rs` untouched.
- Added focused regression coverage in `crates/ef-commander-dedicated-server/tests/g140_dedicated_server_audit_round2_tests.rs` alongside existing `tests/g140_dedicated_server_audit_tests.rs`.
