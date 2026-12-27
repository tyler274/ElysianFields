# MTG Catalog Scale Shard & Lookup Bounds

Module: `ef_mtg_catalog_scale::catalog_shard_and_lookup_bounds`

## Invariants

1. **Shard routing index bounds (`hash % shard_count < shard_count`)**:
   - `route_shard_index_pure` fails closed on `shard_count == 0` or `shard_count > MAX_CATALOG_SHARDS` (`256`) and returns an index strictly inside `0..shard_count`.
   - `clamp_shard_count_pure` and `route_shard_index_clamped_pure` provide total clamped routing without panicking or dividing by zero.
2. **Bounded page lookup slicing (`offset + len <= total`)**:
   - `validate_lookup_page_pure` enforces `len <= MAX_LOOKUP_PAGE_LEN` (`4_096`), checked `offset + len` overflow safety, and `end <= total`.
   - `slice_lookup_page_clamped_pure` always returns a valid half-open `PageRange` within `0..=total`.
3. **Cache capacity clamping & shard shares**:
   - `clamp_default_cache_capacity_pure` idempotently bounds cache capacity into `MIN_CACHE_CAPACITY..=MAX_CACHE_CAPACITY` (`64..=65_536`), reusing `CANONICAL_CHUNK_SIZE` and `CANONICAL_AUDIT_CARD_COUNT`.
   - `shard_load_share_bps_pure` computes overflow-free `u128` basis-point shares inside `0..=BPS_SCALE` (`10_000`).

## Verification

- Integration tests cover invalid shard counts, `usize::MAX` overflow guards, clamped slicing, and `u64::MAX` basis-point shares.
- `CATALOG_SCALE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify shard routing/cache idempotence and page slicing/share bounds.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
