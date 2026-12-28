# Card Search Query Bounds and WUBRG Filter Soundness

Pure-integer, zero-panic, `wasm32`-clean guard module in
`crates/ef-card-search-filter/src/query_bounds_and_ci_soundness.rs`.

## Features

1. **Query Parser Bounds (`validate_query_bounds`)**
   - Caps length (`MAX_QUERY_BYTES = 512`), token count (`MAX_QUERY_TOKENS = 64`),
     and parenthesis nesting depth (`MAX_QUERY_NESTING_DEPTH = 8`).
   - Rejects unbalanced parentheses and unterminated quoted strings with typed errors.
2. **5-Bit WUBRG Color-Identity Soundness (`card_matches_commander_ci_checked`)**
   - Rejects reserved bits above `0x1F` and verifies exact `id<=mask` subset checks.
3. **Order-Independent Result Digest (`compute_sorted_result_digest_hex`)**
   - Sorts and deduplicates result IDs via `BTreeSet` before hashing with
     `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}`.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_query_limits_pure_exact`
- `verify_wubrg_ci_filter_sound_and_rejects_reserved`
