# G140 Clinic Client Audit

Crate: `crates/ef-clinic-client`
Scope: `src/`, `tests/g140_clinic_client_audit_tests.rs`, `docs/game/G140_CLINIC_CLIENT_AUDIT.md`
Base commit: `09db6b4a`

## Findings and Fixes

1. **CRLF injection and unbounded HTTP response guards (`src/http_transport.rs`, `src/lib.rs`)**:
   - Added `has_crlf_or_nul` validation in `LiveHttpClinicTransport::request_raw` rejecting `\r`, `\n`, and `\0` in `method`, `target`, bearer tokens, and header names/values, plus whitespace in `method`/`target`/`name` and `:` in header names.
   - Added and re-exported `MAX_HTTP_RESPONSE_BYTES = 16 MiB`; bounded `stream.read_to_end` using `Read::take(MAX_HTTP_RESPONSE_BYTES + 1)` and enforced `out.len().saturating_add(size) <= MAX_HTTP_RESPONSE_BYTES` in `decode_chunked_body`.
   - Percent-encoded `workspace_id` and `chat_id` query parameters in `poll_stream_events` via shared `crate::wire::percent_encode_query`.
2. **CSP and query decoding hardening (`src/wire.rs`)**:
   - Rejected control characters (CRLF/NUL) and switched unsafe-directive checks to ASCII lowercase in `is_strict_wasm_csp`.
   - Switched `idx + 2` in `percent_decode_query` to `idx.saturating_add(2)`.
3. **Structured JSON error encoding (`src/wasm_abi.rs`)**:
   - Replaced hand-formatted error JSON fallback in `ClinicWasmRuntime::dispatch_json` with `serde_json::json!`.
   - Preserved the intentional 7-writing-system multilingual unit test fixtures in `src/wasm_abi.rs` and the `#[cfg(target_arch = "wasm32")]` raw-pointer C-ABI exports (`ef_alloc`, `ef_dealloc`, `ef_clinic_wasm_dispatch_json`); crate-root `#![forbid(unsafe_code)]` is intentionally omitted for Wasm C-ABI compatibility.

## Tests Added

`crates/ef-clinic-client/tests/g140_clinic_client_audit_tests.rs` (3 tests):
- `strict_wasm_csp_rejects_control_chars_and_uppercase_unsafe_directives`
- `http_transport_rejects_crlf_injection_in_request_components`
- `http_transport_rejects_oversized_chunked_response`

## Verification

- `cargo fmt -p ef-clinic-client -- --check`: PASS
- `cargo clippy -j 2 -p ef-clinic-client --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-clinic-client --lib --tests --offline --locked`: 19 passed, 0 failed (`3` unit, `3` `g140_clinic_client_audit_tests`, `1` `live_server_fullstack`, `12` `m2_physician_journey`)
- `python3 scripts/check_wall.py`: 3503 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
