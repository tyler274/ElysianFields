# G140 Mobile Client Audit (`ef-mobile-client`)

## Scope

Audited all 5 source files under `crates/ef-mobile-client/src/` on branch `feat/g140-mobile-client-audit` (base `75b30067`).

Modified files:
- `crates/ef-mobile-client/src/http_transport.rs`
- `crates/ef-mobile-client/src/transport.rs`
- `crates/ef-mobile-client/src/plugin.rs`
- `crates/ef-mobile-client/src/wasm_abi.rs`

Added files:
- `crates/ef-mobile-client/tests/g140_mobile_client_audit_tests.rs`
- `docs/game/G140_MOBILE_CLIENT_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-mobile-client/src/lib.rs` (pure ASCII)
- `#[cfg(target_arch = "wasm32")]` FFI exports in `wasm_abi.rs` preserved verbatim.

## Findings and Fixes

1. **HTTP/1.1 CRLF injection, query encoding, and response size bounds (`http_transport.rs`)**:
   - Validated `method` (non-empty ASCII uppercase), `target` (starts with `/`, no control bytes or whitespace), and `Authorization` bearer tokens (non-empty, no control bytes or whitespace) at entry of `LiveHttpMobileTransport::request_raw`.
   - Added pure-ASCII RFC 3986 `percent_encode_query_component` for `practice_id` and `patient_id` in `connected_care_status`.
   - Added `MAX_HTTP_RESPONSE_BYTES = 16 MiB` enforced across `read_http1_response_bytes`, `parse_http1_response` (`Content-Length` and unframed bodies), and `decode_chunked_body` to block unbounded OOM reads.
   - Added 2 unit tests in `http_transport::tests`.
2. **Non-finite / negative soft-keyboard insets (`plugin.rs`, `wasm_abi.rs`)**:
   - Sanitized `bottom_inset_px` to `[0.0, 4_096.0]` (with non-finite values mapped to `0.0`) before storing into `SoftKeyboardInsets`.
3. **Pure ASCII source hygiene and saturating counter (`transport.rs`, `plugin.rs`, `wasm_abi.rs`)**:
   - Replaced `U+00A7` in `transport.rs` doc comment with ASCII `Section` and switched `revoke_sessions` counter to `saturating_add(1)`.
   - Escaped `U+2014` em-dashes in `plugin.rs` AccessKit labels as `\u{2014}` (bit-identical runtime labels).
   - Escaped all 115 non-ASCII characters in `wasm_abi.rs` multi-script test strings as explicit `\u{XXXX}` escapes (bit-identical runtime UTF-8 across all 7 writing systems; all 5 `src/*.rs` files are now strictly pure ASCII).

## Verification

- `cargo fmt -p ef-mobile-client -- --check`: PASS
- `cargo clippy -j 2 -p ef-mobile-client --lib --tests --offline --locked -- -D warnings`: PASS (4.21s)
- `cargo test -j 2 -p ef-mobile-client --lib --tests --offline --locked`: PASS (`4` lib + `2` audit + `1` live_mobile_fullstack + `5` m3_mobile_scenarios = `12 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3415 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
