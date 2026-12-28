# G140 Commander TCP Net Audit

Scope: `crates/ef-commander-tcp-net` (branch `feat/g140-commander-tcp-net-audit`, base `ca688005`).

## Summary

Deep code, wire-framing, DoS-defense, auth/isolation, and clean-room audit of all seven source modules under `crates/ef-commander-tcp-net/src/`:

- `src/client.rs` (494 lines after fix)
- `src/cloud_run_keepalive.rs` (581 lines; 4 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/codec.rs` (687 lines)
- `src/lib.rs` (39 lines)
- `src/server.rs` (1070 lines after fix)
- `src/showcase.rs` (300 lines)
- `src/types.rs` (230 lines)

Crate-root `#![forbid(unsafe_code)]` is enabled, all seven `src/*.rs` files contain pure ASCII only with zero `.unwrap()`, `.expect()`, `panic!`, or `unsafe`, `ef_core::digest::fnv1a_64` is reused without new duplicate hash helpers, and all four zero-escape `#[cfg(kani)]` harnesses in `cloud_run_keepalive.rs` remain untouched.

## Findings and Fixes

1. **Unbounded accept loop starvation (`src/server.rs`)**:
   `ReactorState::accept_pending` looped unconditionally until `WouldBlock`, allowing a burst of incoming TCP connections (including at `max_concurrent_connections`) to starve `service_clients()` and shutdown handling. Added `MAX_ACCEPTS_PER_TICK = 16` to bound per-tick accept processing.
2. **Unchecked `+ 256` in server read-buffer ceiling (`src/server.rs`)**:
   `service_clients` computed `self.config.max_payload_bytes.saturating_mul(4) + 256`. Replaced `+ 256` with `.saturating_add(256)` to prevent overflow panics on extreme `max_payload_bytes`.
3. **Zero `max_payload_bytes` accepted by client (`src/client.rs`)**:
   `LiveTcpPodServer::bind_with_config_and_limits` already rejected `max_payload_bytes == 0`, while `LiveTcpClient::from_stream` accepted `0` and silently failed on every frame. Added a fail-closed `max_payload_bytes == 0` check returning `TcpNetError::Protocol`.

## Regression Tests Added

Added `crates/ef-commander-tcp-net/tests/g140_commander_tcp_net_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `client_rejects_zero_max_payload_bytes`
- `server_style_nesting_and_payload_guards_fail_closed`
- `zero_max_payload_rejects_even_tiny_wire_frame`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-commander-tcp-net -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-tcp-net --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.42s)
- `cargo test -j 2 -p ef-commander-tcp-net --lib --test g140_commander_tcp_net_audit_tests --test g140_commander_tcp_net_qa_tests --test cloud_run_keepalive_tests --test purple_team_security_tests --offline --locked`: PASS (15/15: lib 0, `cloud_run_keepalive_tests` 3, `g140_commander_tcp_net_audit_tests` 3, `g140_commander_tcp_net_qa_tests` 3, `purple_team_security_tests` 6)
- `python3 scripts/check_wall.py`: PASS (3357 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `qa_net_chaos_playtest` and `tcp_pod_integration` were skipped in the focused run for host RAM hygiene.
- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified.
