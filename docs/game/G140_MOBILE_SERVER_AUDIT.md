# G140 Audit Report: `ef-mobile-server`

## Scope
- Crate: `crates/ef-mobile-server`
- Base commit: `5016fd8f`
- Files modified:
  - `crates/ef-mobile-server/src/lib.rs`
  - `crates/ef-mobile-server/src/http.rs`
  - `crates/ef-mobile-server/src/server.rs`
  - `crates/ef-mobile-server/src/service.rs`
  - `crates/ef-mobile-server/src/persistence.rs`
  - `crates/ef-mobile-server/tests/g140_mobile_server_audit_tests.rs`
  - `docs/game/G140_MOBILE_SERVER_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/main.rs`, `src/mobile_privacy_and_replay.rs`.

## Findings & Fixes

### 1. Cross-account record injection in `POST /records/ingest` (`src/service.rs`)
- **Severity**: Critical (authorization / tenant isolation)
- `handle_ingest_records` discarded the authenticated `account_id` and accepted client-supplied `record.account_id` directly, allowing Account A to write or overwrite records inside Account B's store.
- **Fix**: Verified every `IncomingBatchItem::Valid(record)` matches `record.account_id == account_id` and returned `403 Forbidden` before mutating state or appending to WAL.

### 2. HTTP request smuggling and unbounded header/line DoS (`src/server.rs`)
- **Severity**: High (DoS / smuggling)
- `parse_request` read unbounded request/header lines, allowed unlimited headers, silently truncated `Content-Length > MOBILE_MAX_BODY_BYTES`, and accepted conflicting duplicate `Content-Length` headers.
- **Fix**: Added `MAX_HEADER_LINE_BYTES = 16_384` and `MAX_HEADER_COUNT = 128`, returned `413 Payload Too Large` on oversized `Content-Length`, rejected malformed or conflicting duplicate `Content-Length` headers with `400 Bad Request`, and returned `405` on unsupported methods.

### 3. Unbounded `owed_sessions` revocation batch (`src/service.rs`)
- **Severity**: Medium (WAL amplification)
- `handle_sign_out` appended an unbounded number of `owed_sessions` entries to the WAL.
- **Fix**: Rejected `owed_sessions.len() > 64` with `400 Bad Request`.

### 4. CRLF / control-char header hardening (`src/http.rs`)
- **Severity**: Medium (header injection)
- `bearer_token()` allowed control/whitespace characters inside tokens, and `to_http1_bytes()` emitted header names/values verbatim.
- **Fix**: Rejected control/whitespace chars in `bearer_token()` and stripped `\r`, `\n`, `\0` (and `:` in header names) in `to_http1_bytes()`.

### 5. Crate-root `#![forbid(unsafe_code)]` and WAL line counter (`src/lib.rs`, `src/persistence.rs`)
- **Severity**: Low (hygiene)
- Added `#![forbid(unsafe_code)]` to `src/lib.rs` and switched `idx + 1` to `idx.saturating_add(1)` in `DurableMobileStore::open`.

## Invariants & Non-Findings
- All 7 `src/*.rs` files are strictly pure ASCII with zero production `.unwrap()`, `.expect()`, or `panic!`.
- `src/mobile_privacy_and_replay.rs`: constant-time `ct_eq_bytes`, 64-slot sliding replay window, privacy redaction policies, and both zero-escape `#[cfg(kani)]` harnesses intact (`MOBILE_SECURITY_KANI_HARNESS_COUNT = 2`).
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-mobile-server -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-mobile-server --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-mobile-server --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
