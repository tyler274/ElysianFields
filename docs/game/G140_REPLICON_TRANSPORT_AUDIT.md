# G140 Audit Report: `ef-replicon-transport`

## Scope

Audited all 9 source files under `crates/ef-replicon-transport/src/`:

- `lib.rs`
- `error.rs`
- `stats.rs`
- `framing.rs`
- `auth.rs`
- `ws_adapter.rs`
- `replication_window_and_seat_filter_bounds.rs`
- `client.rs`
- `server.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, 100% pure ASCII across all 9 source files, zero floating-point arithmetic, zero `unsafe` blocks, zero production `unwrap()`/`expect()`/`panic!`, constant-time token comparison (`ct_eq_bytes`), and both zero-escape Kani harnesses in `replication_window_and_seat_filter_bounds.rs` preserved intact.

## Findings and Remediations

1. **HIGH -- Unbounded outbound `write_buf` growth and lack of partial compaction (`server.rs`, `client.rs`)**
   - Issue: If a slow or stalled peer stopped reading (`WouldBlock`), `enqueue_frame` (server), `queue_control`, and `client_send_packets` (client) appended indefinitely to `write_buf`, enabling memory exhaustion. Partial flushes also advanced `write_offset` without compacting drained prefixes.
   - Fix: Added `MAX_OUTBOUND_BUFFER_BYTES = 1 MiB` on both server and client paths (closing/tearing down fail-closed on overflow) and compacted `write_buf` whenever `write_offset >= write_buf.len() / 2`.

2. **HIGH -- Uncapped TCP accept loop and duplicate WebSocket `Connected` orphan (`server.rs`)**
   - Issue: `accept_tcp_peers` drained an unbounded `accept()` loop in one tick (tick-starvation risk on SYN floods). `poll_ws_peers` overwrote `ws_to_conn` on duplicate `WsInboundFrame::Connected`, orphaning any existing `ServerConn`.
   - Fix: Capped per-tick accepts at `(max_connections * 2).clamp(1, 64)` and ignored duplicate `Connected` events for an already-tracked `WsConnId`.

3. **HIGH -- Unsanitized `AuthHello` `client_label` (`auth.rs`)**
   - Issue: `AuthTable::bind_client` stored arbitrary-length `client_label` strings including control characters, ANSI escapes, zero-width characters, and BiDi overrides.
   - Fix: Added `MAX_CLIENT_LABEL_BYTES = 128` and `sanitize_client_label` (strips ASCII controls, zero-width/BOM, and BiDi override/isolate chars; truncates on UTF-8 char boundaries) and applied it inside `AuthTable::bind_client`.

Informational note: `AuthTable::mint_reconnect_token` derives reconnect tokens using `RandomState` + FNV-1a (adequate for local/loopback/rehearsal sessions; consider upgrading to a CSPRNG/HMAC token generator for internet-exposed deployments without adding dependencies here).

## Verification

Added regression suite `crates/ef-replicon-transport/tests/g140_replicon_transport_audit_tests.rs` (3 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
