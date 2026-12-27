# G140 QA Report: `ef-mtg-catalog-scale`

## Scope
Added offline QA integration tests in `crates/ef-mtg-catalog-scale/tests/g140_mtg_catalog_scale_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering catalog scale bounds, indexing determinism, streaming edge cases, outlier tie-breaking, and ratchet validation. Also fixed one real arithmetic-underflow bug discovered in `crates/ef-mtg-catalog-scale/src/generator.rs`.

## Bug Fix
- `crates/ef-mtg-catalog-scale/src/generator.rs` (`synthesize_template_card`): replaced `(ordinal - 100)` with `ordinal.saturating_sub(100)`. Previously, calling `generate_catalog_chunk` with a seed shorter than `100` cards and `start_index < 100` panicked with integer underflow in debug builds (or wrapped in release builds). Behavior for canonical `seed.len() >= 100` is unchanged.

## Test Coverage
1. `shard_page_cache_and_ratio_bounds_hold_at_extremes`
   - Extreme `u64::MAX` / `u32::MAX` shard routing (`route_shard_index_pure`, `route_shard_index_clamped_pure`).
   - `clamp_cache_capacity_pure` normal, clamped, and above-`MAX_CACHE_CAPACITY` bounds.
   - `PageRange::end_checked` overflow vs normal addition, `slice_lookup_page_clamped_pure` at `usize::MAX` and zero total, `validate_lookup_page_pure` zero-length edge cases.
   - `shard_load_share_bps_pure` and `ratio_bps` overflow-free conservative floor behavior.
2. `short_seed_generator_and_zero_card_zero_chunk_audit_are_safe`
   - Regression test for `generate_catalog_chunk(&[], 0, template_count())` verifying no underflow and deterministic output.
   - `run_catalog_scale_audit(0, 0, ...)` vs `run_catalog_scale_audit(0, 16, ...)` verifying `chunk_size` floor (`1`), zero-division safety, and identical digests.
3. `streaming_edge_cases_outlier_ties_and_ratchet_boundaries`
   - Truncated UTF-8 BOM rejection and zero-face `AtomicStreamCard` rejection.
   - Deterministic `color_identity`/`keywords` deduplication across faces and blank `face_name` fallback.
   - `OutlierAggregator::finalize(0)` uncapped mode and insertion-order-independent `group_key` tie-breaking.
   - `parse_ratchet_json` rejection of `min_synthesized_bps > 10_000`, `to_bulk_baseline` at `10_000` bps, and `evaluate_ratchet` / `enforce_ratchet` rejection of metric BPS values above `BPS_SCALE`.
