# G144 Replicon Sync, Transport, WS Gateway, and XMage Oracle Audit

Deep audit, targeted hardening fixes, and regression QA coverage across four crates:

- `crates/ef-replicon-commander-sync`
- `crates/ef-replicon-transport`
- `crates/ef-ws-multiplayer-gateway`
- `crates/ef-xmage-log-oracle`

## Scope and Security Findings

### Fixed Production Gaps

1. **`crates/ef-ws-multiplayer-gateway/src/http.rs` (`validate_download_base_url`)**
   - Now rejects percent-encoded traversal, path separator, NUL, and double-encoding sequences (`%2e`, `%2f`, `%5c`, `%00`, `%25`).
   - On `https://` URLs, now extracts the authority before the first `/` and rejects empty authority or authority containing `@`, `?`, or `#`.
2. **`crates/ef-ws-multiplayer-gateway/src/ws.rs` (`normalize_origin_host_for_scheme`)**
   - Now rejects `#` and `\` in `Host` headers, matching `normalize_origin`.
3. **`crates/ef-ws-multiplayer-gateway/src/ai_inference_proxy.rs` (`fold_proxy_char`, `scrub_proxy_spoiler`)**
   - Extended invisible character folding to strip `U+180E` and `U+2061..=U+2065`.
   - Widened BiDi reverse-scan trigger to cover `U+061C`, `U+200F`, `U+202D`, `U+202E`, `U+2066`, and `U+2067`.
4. **`crates/ef-replicon-transport/src/auth.rs` (`sanitize_client_label`)**
   - Extended sanitization to strip soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), and invisible format operators (`U+2060..=U+2065`).

### Verified Clean Areas

- `crates/ef-replicon-commander-sync`:
  - Zero-leak separation across owners, opponents, and spectators for live hidden zones (`hand`, `library_order`, `face_down`), private decklists, and unrevealed Ante hidden-deal terms.
  - Strictly monotonic delta tick rejection (`incoming_tick > last_seen_tick`) and fail-closed escrow risk checks (`starters_at_risk == 0`, `designs_at_risk == 0`).
- `crates/ef-replicon-transport`:
  - Seat filter bitmask enforcement (`0..4`, zero cross-seat leakage, reserved bits rejected), replication window bounds (`1..=256`), packet rate cap clamping (`1..=512`), and frame/seat caps.
- `crates/ef-ws-multiplayer-gateway`:
  - Fail-closed RFC 6455 frame parsing (`MAX_CONTROL_PAYLOAD_BYTES = 125`, `MAX_WS_FRAME_BYTES = 1_048_576`, strict masking, RSV, and minimal length encoding).
- `crates/ef-xmage-log-oracle`:
  - Input byte ceiling (`MAX_ORACLE_INPUT_BYTES = 16 MiB`), monotonic turn validation (`MAX_LOG_TURN_CAP = 500`), per-turn action caps (`MAX_ACTIONS_PER_TURN_CAP = 512`), and exact checked `parsed + ignored + error == total` conservation.

## Added QA Suites

All added suites use `#![forbid(unsafe_code)]` and pure ASCII:

- `crates/ef-replicon-commander-sync/tests/g144_replicon_sync_audit_qa.rs` (4 tests)
- `crates/ef-replicon-transport/tests/g144_replicon_transport_audit_qa.rs` (3 tests)
- `crates/ef-ws-multiplayer-gateway/tests/g144_ws_gateway_audit_qa.rs` (4 tests)
- `crates/ef-xmage-log-oracle/tests/g144_xmage_oracle_audit_qa.rs` (3 tests)

## Offline Verification Results

- `cargo fmt -p ef-replicon-commander-sync -p ef-replicon-transport -p ef-ws-multiplayer-gateway -p ef-xmage-log-oracle -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-replicon-commander-sync -p ef-replicon-transport -p ef-ws-multiplayer-gateway -p ef-xmage-log-oracle --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-replicon-commander-sync -p ef-replicon-transport -p ef-ws-multiplayer-gateway -p ef-xmage-log-oracle --lib --tests`: PASS (`205/205`)
  - `ef-replicon-commander-sync`: `64/64` (`lib` 0, `adversarial_zero_leak` 33, `delta_fow_and_escrow_sync_tests` 3, `g120_e2e_commander_soak` 1, `g140_replicon_commander_sync_audit_tests` 4, `g140_replicon_commander_sync_qa_tests` 3, `g142_replicon_sync_privacy_qa` 4, `g144_replicon_sync_audit_qa` 4, `g95_multiplayer_qa` 6, `privacy_autopass_ante_sync_tests` 6)
  - `ef-replicon-transport`: `42/42` (`lib` 0, `g140_replicon_4p_security_qa_tests` 4, `g140_replicon_transport_audit_tests` 3, `g141_replicon_transport_qa` 3, `g142_replicon_hidden_info_qa` 3, `g144_replicon_transport_audit_qa` 3, `loopback_tcp` 9, `replication_window_and_seat_filter_bounds_tests` 2, `unit_transport` 15)
  - `ef-ws-multiplayer-gateway`: `49/49` (`lib` 0, `main` 0, `desktop_wasm_crossplay_e2e` 2, `g128_cloud_run_and_ai_proxy_tests` 4, `g140_ws_multiplayer_gateway_audit_tests` 3, `g140_ws_multiplayer_gateway_qa_tests` 3, `g144_ws_gateway_audit_qa` 4, `g95_multiplayer_qa` 3, `privacy_and_replay_guard_tests` 3, `ws_gateway_integration` 23, `ws_origin_allowlist_tests` 4)
  - `ef-xmage-log-oracle`: `50/50` (`lib` 0, `commander_corner_case_parity_tests` 10, `commander_parity_tests` 4, `g140_xmage_log_oracle_audit_tests` 4, `g140_xmage_log_oracle_qa_tests` 3, `g143_xmage_oracle_qa` 2, `g144_xmage_oracle_audit_qa` 3, `log_turn_order_and_action_bounds_tests` 2, `xmage_log_oracle_tests` 22)
- `python3 scripts/check_wall.py`: PASS (`4020 file(s) scanned, 0 violations` prior to adding this doc; re-verified after adding this doc before commit).
