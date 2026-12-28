# G140 Deep Audit: `ef-clinic-desktop`

Ticket: `DAB-2898` (`[G140.560]`)
Branch: `feat/g140-ef-clinic-desktop-audit` (off `09db6b4a`)
Crate: `crates/ef-clinic-desktop`

## Scope

Full security, bounds, overflow/underflow, determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of all 9 source files in `crates/ef-clinic-desktop/src/`:

- `lib.rs`, `main.rs`, `clipboard.rs`, `config.rs`, `demo.rs`, `smoke.rs`, `ui.rs`, `worker.rs`, `workflows.rs`.

No edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or any other crate. Zero external dependencies were added.

## Findings and Targeted Fixes

1. **Missing crate-root `#![forbid(unsafe_code)]` (HIGH)** - `src/lib.rs`
   - Added crate-root `#![forbid(unsafe_code)]`.
2. **HTTP worker response OOM DoS, `Content-Length` overflow, header/path CRLF injection, and path-segment traversal (HIGH)** - `src/worker.rs`
   - Added `MAX_HTTP_RESPONSE_BYTES = 16 MiB` and `MAX_HTTP_HEADER_BYTES = 64 KiB` enforced inside `http_json_request` read loop and header parsing.
   - Replaced unchecked `pos + 4 + len` with `pos.checked_add(4).and_then(|v| v.checked_add(len))` and rejected oversized/malformed `Content-Length` headers (preserving parse error details).
   - Rejected non-`/`-prefixed paths, whitespace, and control characters in HTTP request paths and `Authorization: Bearer` session tokens.
   - Added `is_safe_api_path_segment` rejecting empty, `.`, `..`, `/`, `\`, `?`, `#`, `%`, whitespace, and control chars; enforced on `workspace_id`, `conversation_id`, and `action` path segments across `execute_fetch_workflow_snapshot`, `execute_reply_card_mutation`, `execute_copy_reply`, and `execute_issue_connected_care_invite`.
3. **Server URL authority smuggling, CRLF/control chars, and port 0 guards (HIGH)** - `src/config.rs`
   - Hardened `parse_server_socket_addr` to reject whitespace/control characters, split authority on `/`, `?`, and `#`, reject `@` userinfo smuggling and `\`, and reject `port == 0` for both direct `SocketAddr` parses and resolved hostnames.
4. **Defensive ring-buffer eviction loop (MEDIUM)** - `src/clipboard.rs`
   - Switched `if self.entries.len() >= self.capacity` in `InMemoryClipboard::push` to `while`.
5. **Pure-ASCII cleanup (LOW)** - `src/lib.rs`, `src/config.rs`, `src/ui.rs`
   - Replaced 3 `U+2014` em dashes (window title, `usage_text()`, and `ui.rs` comment) with ASCII `-`, making all 9 `src/*.rs` files 100% pure ASCII.

## Regression Tests Added

Added `crates/ef-clinic-desktop/tests/g140_clinic_desktop_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):

- `server_url_parser_rejects_control_userinfo_backslash_and_port_zero`
- `api_path_segment_validator_blocks_traversal_separators_and_controls`
- `live_worker_rejects_overflow_content_length_and_traversal_conversation_id`

## Verification

All offline gates passed (`CARGO_BUILD_JOBS=1 -j 1 --offline --locked`):

- `cargo fmt -p ef-clinic-desktop -- --check`: PASS
- `cargo clippy -j 1 -p ef-clinic-desktop --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 3.02s)
- `cargo test -j 1 -p ef-clinic-desktop --lib --tests --offline --locked`: PASS (`27/27`: lib 1, bin 0, `desktop_integration` 11, `g140_clinic_desktop_audit_tests` 3, `live_clinic_worker_e2e` 6, `workstation_tabs_e2e` 6)
- `python3 scripts/check_wall.py`: PASS (`3503 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`DRY Ratchet: PASS`, `Merge Candidates (0)`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room & pure-ASCII scan: PASS across all 9 `src/*.rs`, new test file, and this report (0 non-ASCII, 0 host paths, 0 proof assumption escapes, 0 ticket IDs in `crates/`, 0 gated v4.x tokens, 0 attribution markers).
