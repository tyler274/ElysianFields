# G140.262: `m1-web-delivery` COOP/COEP/CORP Isolation Headers

## Summary
Added `crates/m1-web-delivery/src/cross_origin_isolation.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero new dependencies, `wasm32`-clean) and re-exported its public API from `crates/m1-web-delivery/src/lib.rs` to close the gap noted in G140.258.

## Public API
- Constants:
  - `COOP_HEADER_NAME` = `"Cross-Origin-Opener-Policy"`, `COOP_SAME_ORIGIN` = `"same-origin"`
  - `COEP_HEADER_NAME` = `"Cross-Origin-Embedder-Policy"`, `COEP_REQUIRE_CORP` = `"require-corp"`
  - `CORP_HEADER_NAME` = `"Cross-Origin-Resource-Policy"`, `CORP_SAME_ORIGIN` = `"same-origin"`
- `build_isolation_headers(include_corp: bool) -> Vec<(&'static str, &'static str)>`
- `verify_isolation_headers(headers: &[(&str, &str)], require_corp: bool) -> Result<VerifiedIsolationHeaders, CrossOriginIsolationError>`

## Fail-Closed Invariants
- Matches header names and values case-insensitively after trimming whitespace while ignoring unrelated headers.
- Rejects control characters (CRLF/NUL injection), empty values, duplicate isolation headers, missing required headers (`COOP`, `COEP`, and `CORP` when `require_corp == true`), and unsafe or unexpected values (`unsafe-none`, `credentialless`, `cross-origin`, etc.).

## Verification
- Unit tests in `src/cross_origin_isolation.rs` and integration QA test `coop_coep_corp_isolation_headers_build_and_verify_fail_closed` in `tests/g140_m1_web_delivery_qa_tests.rs`.
- Updated `docs/game/G140_M1_WEB_DELIVERY_QA.md`.
