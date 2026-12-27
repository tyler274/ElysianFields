# G140.258: `m1-web-delivery` QA Verification

## Scope
Integration QA suite in `crates/m1-web-delivery/tests/g140_m1_web_delivery_qa_tests.rs` exercising the public API of `m1-web-delivery` with zero source edits and zero new dependencies.

## Verified Invariants
- **WASM Bundle Budget, Cache TTL, and Chunk Sizing Bounds**:
  - `clamp_wasm_bundle_bytes_pure` and `validate_wasm_bundle_bytes_pure` enforce `MAX_WASM_BUNDLE_BYTES` (`16 MiB`) fail-closed.
  - `clamp_cache_ttl_seconds_pure` and `validate_cache_ttl_seconds_pure` enforce `0..=MAX_CACHE_TTL_SECONDS` (`31_536_000` s).
  - `compute_bundle_chunk_count_checked_pure` and `compute_bundle_chunk_count_clamped_pure` guard chunk sizes into `64 KiB..=4 MiB` and compute exact overflow-free ceiling chunk counts.
- **Strict CSP Verification**:
  - Canonical `WEB_APP_CSP` and `MV3_POPUP_CSP` parse deterministically and enforce exact source requirements (`script-src 'self' 'wasm-unsafe-eval'`, `frame-ancestors 'none'` on WebApp, `object-src 'self'` on MV3).
  - Rejects empty policies, duplicate directives, forbidden sources (`'unsafe-inline'`, `'unsafe-eval'`, `'unsafe-hashes'`, `*`, `data:`, `http://`, `https://`), and unexpected directive sources.
- **Subpath Mount Normalization and Traversal Defense**:
  - `NormalizedOrigin::parse` rejects empty strings, non-HTTP(S) schemes, paths, queries, and fragments.
  - `SubpathMount` enforces segment boundaries on `/elysianfields`, strips prefixes cleanly, and blocks `..`, `%5c`, backslashes, and external URLs.

## Observed Scope Note
- `m1-web-delivery` currently owns CSP, cache-TTL bounds, bundle-budget bounds, subpath normalization, graphics fallback, and context-loss recovery; it does not currently expose COOP/COEP header builders or asset content-hash helpers.
