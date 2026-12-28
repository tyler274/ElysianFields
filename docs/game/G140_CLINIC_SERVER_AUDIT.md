# `ef-clinic-server` Deep Security, Bounds, and Determinism Audit

## Scope

- Crate: `crates/ef-clinic-server`
- Audited source files: `src/lib.rs`, `src/main.rs`, `src/http.rs`, `src/rate_limit.rs`, `src/static_files.rs`, `src/server.rs`, `src/intelligence.rs`, plus targeted scans of `src/persistence.rs`, `src/service.rs`, and `src/workflows.rs`.

## Findings and Fixes

1. **Missing `#![forbid(unsafe_code)]` (`src/lib.rs`)**:
   - Added crate-root `#![forbid(unsafe_code)]`.
2. **Unbounded HTTP line/header parsing and request-smuggling gaps (`src/server.rs`)**:
   - Replaced unbounded `BufRead::read_line` calls with bounded `read_line_bounded` enforcing `MAX_REQUEST_LINE_BYTES` (`8 KiB`), `MAX_HEADER_LINE_BYTES` (`8 KiB`), `MAX_REQUEST_HEADERS` (`64`), valid UTF-8, and control-character rejection.
   - Rejected `Transfer-Encoding` headers, duplicate conflicting `Content-Length` headers, and empty header names with `400 Bad Request`.
   - Replaced `U+00A7` doc/comment glyph with pure ASCII `sec.`.
3. **CRLF response-splitting defense in depth (`src/http.rs`)**:
   - Stripped `\r` and `\n` characters from header names/values inside `HttpResponse::to_http1_bytes`.
4. **Unbounded per-IP rate-limiter map (`src/rate_limit.rs`)**:
   - Added `MAX_RATE_LIMIT_IPS` (`10_000`) and `tracked_ips()`. When a new IP arrives at capacity, expired queues are pruned first; if still full, the limiter fails closed with `RateLimitDecision::Exceeded`.
5. **Unbounded static asset read (`src/static_files.rs`)**:
   - Added `MAX_STATIC_ASSET_BYTES` (`64 MiB`) and rejected oversized files with `413 Payload Too Large` before calling `fs::read`.
6. **Non-ASCII demo message glyph (`src/service.rs`)**:
   - Replaced `U+2014` em dash in `seed_demo_reply_conversation` with ASCII ` - `.

## Non-Blocking Observations

- `DurableClinicStore::open` and `sync_new_entries` in `src/persistence.rs` use `read_line` on the trusted local WAL file; consider bounding line length there if WAL files can ever be written by untrusted peers.

## Verification

- `cargo fmt -p ef-clinic-server -- --check`: PASS
- `cargo clippy -j 2 -p ef-clinic-server --lib --tests --offline --locked -- -D warnings`: PASS (2.80s)
- `cargo test -j 2 -p ef-clinic-server --lib --tests --offline --locked`: PASS (`14/14`: 4 lib, 0 bin, 3 `g140_clinic_server_audit_tests`, 1 `multi_instance_scale`, 1 `telemetry_and_shutdown`, 3 `vertical_slice_e2e`, 2 `workflow_http_api`)
- `python3 scripts/check_wall.py`: PASS (`3503` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `direct_external_deps=0`)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=8 src_checked=10 escapes=0`
