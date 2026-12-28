# Mobile Server Privacy and Anti-Replay Hardening

Pure-Rust, zero-`unsafe`, `wasm32`-clean hardening module in
`crates/ef-mobile-server/src/mobile_privacy_and_replay.rs`.

## Guarantees

1. **Constant-Time Token Verification** (`ct_eq_bytes`,
   `verify_mobile_session_token`): Length-safe, zero-early-exit comparison
   rejecting empty expected tokens.
2. **64-Slot Sliding Anti-Replay Window** (`MobileReplayWindow`): Rejects
   sequence `0`, duplicates, stale packets behind `highest - 63`, and forward
   jumps exceeding `64`.
3. **Closed Snapshot Redaction** (`project_mobile_snapshot`): Under
   `MobileSessionVisibility::Closed`, non-owner/non-host viewers receive empty
   `private_hand`, `decklist_cards`, and `commanders` with safe counts only and
   a deterministic digest reusing `ef_core::digest::fnv1a_64`.

## Verification

- `cargo fmt -p ef-arena-gui-e2e -p ef-engine-mcp -p ef-mobile-server -- --check`
- `cargo clippy -p ef-mobile-server --all-targets --offline --locked -- -D warnings`
- `cargo test -p ef-mobile-server --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify all anti-replay
rejection paths and `Closed` visibility redaction for non-owner/non-host viewers.
