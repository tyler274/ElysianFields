# G140 Public Site Audit

Crate: `crates/ef-public-site`
Scope: `src/`, `tests/g140_public_site_audit_tests.rs`, `docs/game/G140_PUBLIC_SITE_AUDIT.md`
Base commit: `f11ddf39`

## Findings and Fixes

1. **Bounded HTTP/1.1 request parsing and smuggling guards (`src/server.rs`)**:
   - Added `MAX_HEADER_LINE_BYTES = 8 KiB` and `MAX_REQUEST_HEADERS = 64` with `read_line_bounded` (`BufRead::take` + `read_until(b'\n')`) replacing unbounded `read_line` calls on the request line and headers.
   - Rejected `Transfer-Encoding` headers, conflicting duplicate `Content-Length` headers, and non-UTF-8 header lines with `400 Bad Request`.
   - Added `strip_crlf` in `serialize_http1` as defense-in-depth against CRLF header injection.
2. **Bounded per-IP ingress rate limiter (`src/router.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_INGRESS_BUCKETS = 10_000`.
   - In `PublicIngressGuard::check`, pruned expired buckets when at capacity and failed closed with `429` if still full; switched bucket count increment to `saturating_add(1)`.
3. **Bounded isolated demo engine (`src/demo.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_DEMO_SESSIONS = 1_024`, `MAX_VISITOR_ID_LEN = 128`, and `MAX_DEMO_PROMPT_LEN = 2_048` with typed `DemoError` variants.
   - Switched turn counting to `u32::try_from`, `saturating_add`, and `saturating_sub`.
4. **XML and JSON output encoding (`src/router.rs`)**:
   - Escaped `legal_route` and `state_slug` in `render_sitemap_xml` with `escape_html`.
   - Replaced hand-formatted JSON error string in `handle_demo_turn` with `serde_json::to_string(&serde_json::json!({ "error": ... }))`.
5. **Preserved invariants**:
   - Crate-root `#![forbid(unsafe_code)]`, 100% pure ASCII across all 9 `src/*.rs`, and `ef_core::digest::sha256_hex` reuse remain intact.

## Tests Added

`crates/ef-public-site/tests/g140_public_site_audit_tests.rs` (4 tests):
- `ingress_guard_caps_distinct_buckets_and_prunes_expired`
- `synthetic_demo_enforces_field_lengths_and_session_cap`
- `sitemap_escapes_injected_state_code_xml`
- `tcp_server_rejects_transfer_encoding_and_oversized_header_line`

## Verification

- `cargo fmt -p ef-public-site -- --check`: PASS
- `cargo clippy -j 2 -p ef-public-site --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-public-site --lib --tests --offline --locked`: 15 passed, 0 failed (`0` lib, `0` bin, `1` `dei_finder_filtering`, `4` `g140_public_site_audit_tests`, `3` `g140_public_site_qa_tests`, `3` `public_server_tcp_e2e`, `3` `scn_m3_0018_0019_public_and_dei`, `1` `telemetry_and_shutdown`)
- `python3 scripts/check_wall.py`: 3496 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
