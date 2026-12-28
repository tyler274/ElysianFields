# Net Session Sync Sequence and Delta Bounds

Pure-integer, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-net-session-sync/src/session_sequence_and_delta_bounds.rs`.

## Invariants

- **Monotonic sequence progression**: `advance_session_seq_pure` rejects stale or replayed sequence numbers (`received_seq <= last_seq`) without mutating state. `checked_next_seq_pure` fails closed at `u64::MAX`.
- **Delta packet byte cap**: `MIN_DELTA_BYTES = 1`, `MAX_DELTA_BYTES = 65_536`; empty and oversized payloads fail closed.
- **Exact packet flow conservation**: `check_packet_flow_conservation_pure` enforces `acked + in_flight + dropped == sent` via `u128` addition with `in_flight <= max_in_flight <= 256`.

## Proof Harnesses

- `kani_session_sequence_strictly_monotonic_and_overflow_safe` (unconditional, zero assumption escapes)
- `kani_delta_bytes_clamp_and_packet_conservation` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-net-session-sync -- --check`
- `cargo clippy -j 2 -p ef-net-session-sync --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-net-session-sync --offline --locked`
- `cargo test -j 2 -p ef-net-session-sync --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
