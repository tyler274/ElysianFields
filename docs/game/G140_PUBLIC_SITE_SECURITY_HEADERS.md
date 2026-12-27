# G140 Public Site Security Headers

Scope: `crates/ef-public-site` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Changes

- Added `insert_security_headers` helper in `crates/ef-public-site/src/router.rs` emitting:
  - `X-Content-Type-Options: nosniff`
  - `Content-Security-Policy: default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'self'`
  - `X-Frame-Options: DENY`
  - `Referrer-Policy: strict-origin-when-cross-origin`
- Wired `insert_security_headers` into `PublicResponse::html`, `PublicResponse::text`, and TCP-level `server::simple_text_response` so all router and error responses carry consistent baseline hardening headers.
- Added regression assertions in `crates/ef-public-site/tests/g140_public_site_qa_tests.rs` covering static 200 routes, 404 routes, and 413 ingress rejections.
