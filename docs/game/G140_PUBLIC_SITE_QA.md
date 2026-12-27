# G140 Public Site QA

Integration test suite for `ef-public-site` added in
`crates/ef-public-site/tests/g140_public_site_qa_tests.rs` (complementing
`tests/dei_finder_filtering.rs`, `tests/public_server_tcp_e2e.rs`,
`tests/scn_m3_0018_0019_public_and_dei.rs`, and
`tests/telemetry_and_shutdown.rs`).

## Scope and Coverage

1. **Static route validation, traversal rejection, and XSS escaping**
   - Verifies status, `Content-Type`, `Cache-Control`, `CDN-Cache-Control`,
     `X-Content-Type-Options: nosniff`, and `X-Request-Id` across `/`,
     `/mobile`, `/invite`, `/demo`, `/robots.txt`, `/sitemap.xml`, `/health`,
     `/healthz`, `/readyz`, and `/metrics`.
   - Verifies staging-only `/grafana` routes return `404` (`no-store`) in
     `Production` and `200` (`no-store`, `CDN-Cache-Control: no-store`) in
     `Staging`.
   - Verifies traversal-like paths, wrong file extensions, and missing shard
     paths fail closed with `404`, `no-store`, and `noindex, nofollow`.
   - Verifies malformed percent-encoding in query strings does not panic.
   - Verifies XSS payloads in 404 paths, `escape_html`, and
     `render_semantic_page` escape special HTML characters with zero `<canvas>`.

2. **Header invariants, ingress limits, and metrics privacy**
   - Verifies `/invite` emits `X-Robots-Tag: noindex, nofollow` and echoes
     caller `X-Request-Id`.
   - Verifies exact `PUBLIC_MAX_BODY_BYTES` passes the body-size guard while
     `PUBLIC_MAX_BODY_BYTES + 1` returns `413` (`no-store`) without consuming
     rate-limit budget.
   - Verifies rate-limit exhaustion returns `429` with `Retry-After: 60` and
     resets cleanly after the window elapses.
   - Verifies `/metrics` reports only zero-PHI status-class counters without
     leaking client IPs or request paths.

3. **Deterministic asset manifest hashing and service worker retention**
   - Verifies `DeiStateShard::serialize_with_version()` produces a repeatable
     64-character lowercase hex SHA-256 matching `ef_public_site::sha256_hex`.
   - Verifies `/recovery/data/<state>.json` and `/dei/data/<state>.json` serve
     `public, max-age=31536000, immutable` with quoted `ETag` matching
     `version_sha256`, and update deterministically when shard data changes.
   - Verifies `DeiServiceWorkerCache` retains the installed JS+Wasm asset pair.

## Observed Header / Security Boundaries

- `PublicSiteRouter` and TCP-level `simple_text_response` emit
  `X-Content-Type-Options: nosniff`, `Content-Security-Policy`,
  `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`,
  `Cache-Control`, `CDN-Cache-Control` (on `no-store` responses),
  `X-Robots-Tag` (on `/invite`), and `X-Request-Id`.
- `crates/ef-public-site/src/lib.rs` does not declare `#![forbid(unsafe_code)]`;
  the new QA integration test file declares it at crate-test root.
