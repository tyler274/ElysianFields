# M1 Web Delivery Bundle Budget and Cache TTL Bounds

Pure-integer, zero-float, `wasm32`-clean bounds module added to
`crates/m1-web-delivery/src/bundle_budget_and_cache_ttl_bounds.rs`.

## Scope and Constants

- Reuses `subpath::MOUNT_PREFIX` (`"/elysianfields"`).
- Compressed WASM bundle budget: `MAX_WASM_BUNDLE_BYTES = 16 MiB` (`16_777_216` bytes), default target `8 MiB`.
- Cache TTL bounds: `MIN_CACHE_TTL_SECONDS = 0`, `DEFAULT_CACHE_TTL_SECONDS = 3_600`, `MAX_CACHE_TTL_SECONDS = 31_536_000`.
- Streaming chunk size bounds: `MIN_BUNDLE_CHUNK_BYTES = 64 KiB`, `DEFAULT_BUNDLE_CHUNK_BYTES = 512 KiB`, `MAX_BUNDLE_CHUNK_BYTES = 4 MiB`.
- Zero floating-point math, zero unordered maps, zero wall-clock APIs, zero PRNG, `#![forbid(unsafe_code)]`.

## Guarantees

1. **Bundle Budget & Cache TTL Clamping** (`clamp_wasm_bundle_bytes_pure`, `clamp_cache_ttl_seconds_pure`):
   - Enforces `[0, 16 MiB]` on compressed bundles and `[0, 31_536_000]` seconds on cache TTL with fail-closed `validate_*` helpers.
2. **Checked Chunk-Count Sizing** (`compute_bundle_chunk_count_checked_pure`, `compute_bundle_chunk_count_clamped_pure`):
   - Computes exact overflow-free ceiling chunk counts bounded by `MAX_WASM_BUNDLE_BYTES / MIN_BUNDLE_CHUNK_BYTES`.
   - Satisfies `chunks * eff_chunk >= eff_bundle` and `(chunks - 1) * eff_chunk < eff_bundle` for non-empty bundles.

## Kani Harnesses

Two unconditional, zero-escape `#[cfg(kani)]` proof harnesses:

- `proof_wasm_bundle_budget_and_cache_ttl_bounds`
- `proof_bundle_chunk_count_ceiling_exact_and_bounded`
