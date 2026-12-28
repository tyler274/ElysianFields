# Multi-Pod Isolation & Reconnect Anti-Replay Guards

Deterministic, zero-Bevy, `wasm32`-clean isolation and replay guards in
`crates/ef-multiplayer-pod-server/src/pod_isolation_and_replay.rs`.

## Guarantees

1. **Cross-Pod State Isolation**
   - `verify_unique_pod_registry` rejects zero or duplicate `pod_id`s.
   - `validate_pod_command_scope` enforces exact pod match, unique seat
     bindings, and constant-time session token verification (`ct_eq_bytes`).

2. **Seat-Scoped Visibility Redaction**
   - Reuses `ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask}`
     with zero duplicate visibility enums.
   - Cross-pod projections fail closed. Hidden hands and library top card stay
     owner-only even under `FullOpenDecklists`.

3. **64-Slot Reconnect Anti-Replay Cursor**
   - `PodReplayCursor` / `evaluate_replay_cursor` rejects `0`, duplicates,
     stale sequences aged `>= 64`, and forward jumps `> 64` without mutating
     state.

4. **Unanimous 4-Seat Ante Consensus**
   - `evaluate_four_seat_ante_consensus` fails closed on any decline or missing
     vote, keeping starter decks and learned designs unconditionally protected.
   - Reuses `crate::pod::fnv1a_64_bytes` (zero new local hash helpers).

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_replay_cursor_rejects_zero_stale_dup_and_large_jump` (zero escapes)
- `proof_ante_consensus_requires_all_four_opt_ins` (zero escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-multiplayer-pod-server -- --check`
- `cargo clippy -p ef-multiplayer-pod-server --all-targets --offline --locked -- -D warnings`
- `cargo test -p ef-multiplayer-pod-server --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
