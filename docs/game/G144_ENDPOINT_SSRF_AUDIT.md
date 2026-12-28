# G144.10 Endpoint and SSRF Audit

Offline SSRF and transport-boundary audit across three crates on branch
`feat/g144-endpoint-ssrf-audit` (base `9b0f1dd9`).
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Audit Findings and Fix

1. `crates/ef-vrm-stage/src/voicebox.rs` (`VoiceboxEndpoint::parse_loopback`)
   - Previously split the authority component on `['/', '?', '#']`, allowing unslashed
     query/fragment suffixes directly after the host (for example `http://127.0.0.1?host=evil`,
     `http://127.0.0.1#frag`, `http://[::1]?host=evil`).
   - Hardened to split authority strictly on `'/'` while continuing to accept valid path+query
     URLs such as `http://127.0.0.1:8080/synth?format=wav`.
   - Verified existing guards reject userinfo (`@`), percent-encoded host spoofing, backslashes
     (`\`), whitespace/control characters, invalid/zero/non-`u16` ports, trailing junk after
     `[::1]`, and non-plain-HTTP schemes (`https`, `ws`, `wss`, `file`).
2. `crates/ef-multiplayer-pod-server`
   - Confirmed zero URL/HTTP/WS string validators exist. The crate operates on in-memory pod
     directory identifiers and strict lowercase 16-hex reconnect tokens.
   - Zero production defects found.
3. `crates/ef-commander-tcp-net`
   - Confirmed zero URL/HTTP/WS downgrade paths exist. Transport binds and connects using typed
     `SocketAddr` / `ToSocketAddrs` with pre-allocation `EFNT` header validation and strict server
     resource limits.
   - Zero production defects found.

## Added Test Suites

1. `crates/ef-vrm-stage/tests/g144_voicebox_ssrf_qa.rs` (1 test, `#![forbid(unsafe_code)]`)
   - `voicebox_endpoint_rejects_ssrf_userinfo_query_backslash_and_non_http`
2. `crates/ef-multiplayer-pod-server/tests/g144_pod_server_endpoint_audit_qa.rs` (1 test, `#![forbid(unsafe_code)]`)
   - `pod_config_directory_and_reconnect_token_guards_fail_closed`
3. `crates/ef-commander-tcp-net/tests/g144_tcp_net_addr_frame_qa.rs` (1 test, `#![forbid(unsafe_code)]`)
   - `tcp_server_limits_keepalive_and_frame_header_guard_fail_closed`

## Verification Results

Commands executed offline via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

| Gate | Result |
| --- | --- |
| `cargo fmt -p ef-vrm-stage -p ef-multiplayer-pod-server -p ef-commander-tcp-net -- --check` | PASS |
| `cargo clippy -j 2 --offline --locked -p ef-vrm-stage -p ef-multiplayer-pod-server -p ef-commander-tcp-net --all-targets -- -D warnings` | PASS (0 warnings, 0.68s) |
| `cargo test -j 2 --offline --locked -p ef-vrm-stage -p ef-multiplayer-pod-server -p ef-commander-tcp-net --lib --tests` | PASS (113/113, 10.43s build) |
| `python3 scripts/check_wall.py` | PASS (`3876 file(s) scanned, 0 violations`) |

Per-crate and per-binary test breakdown:

- `ef-commander-tcp-net`: **56/56**
  - `src/lib.rs`: 0
  - `tests/cloud_run_keepalive_tests.rs`: 3
  - `tests/g140_commander_tcp_net_audit_tests.rs`: 3
  - `tests/g140_commander_tcp_net_qa_tests.rs`: 3
  - `tests/g144_tcp_net_addr_frame_qa.rs`: 1
  - `tests/g54_tcp_ruleset_tests.rs`: 1
  - `tests/purple_team_security_tests.rs`: 6
  - `tests/qa_net_chaos_playtest.rs`: 8
  - `tests/tcp_pod_integration.rs`: 31
- `ef-multiplayer-pod-server`: **36/36**
  - `src/lib.rs`: 0
  - `tests/g140_multiplayer_pod_server_audit_tests.rs`: 3
  - `tests/g140_multiplayer_pod_server_qa_tests.rs`: 4
  - `tests/g142_privacy_reconnect_qa.rs`: 3
  - `tests/g143_multiplayer_pod_server_qa.rs`: 2
  - `tests/g144_pod_server_endpoint_audit_qa.rs`: 1
  - `tests/pod_isolation_and_replay_tests.rs`: 3
  - `tests/pod_server_tests.rs`: 20
- `ef-vrm-stage`: **21/21**
  - `src/lib.rs`: 0
  - `tests/g140_vrm_stage_audit_tests.rs`: 3
  - `tests/g140_vrm_stage_qa_tests.rs`: 3
  - `tests/g143_vrm_stage_qa.rs`: 3
  - `tests/g144_voicebox_ssrf_qa.rs`: 1
  - `tests/stage_camera_and_light_bounds_tests.rs`: 2
  - `tests/vrm_stage_theater.rs`: 9
