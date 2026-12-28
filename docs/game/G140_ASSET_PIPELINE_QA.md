# G140 Asset Pipeline QA

Integration QA suite `crates/ef-asset-pipeline/tests/g140_asset_pipeline_qa_tests.rs`
validates three contracts strictly through the public API of `ef-asset-pipeline`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Stage ordering and batch item-cap bounds**:
   Checks the full 3x3 `can_advance_stage_pure` matrix, `rank`/`from_rank` round-tripping,
   `validate_stage_sequence_pure` forward single-step progression and fail-closed rejections
   for empty, skipped, and backward transitions, and `clamp_import_batch_cap_pure` limits.
2. **Import manifest byte budget and content-address hex format checks**:
   Checks strict 64-character lowercase hex digest validation (`validate_lower_hex_digest_pure`),
   overflow-safe `checked_accumulate_batch_bytes_pure`, and fail-closed rejections in
   `validate_import_manifest_batch` for schema mismatch, item-cap overflow, invalid/traversal
   keys, duplicate keys, malformed digests, and byte-budget overflow. Note: this crate validates
   64-hex content-address format without computing raw SHA-256 hashes (hashing lives in
   `ef-core` and baker crates).
3. **Deterministic unified manifest validation**:
   Verifies repeat equality and serde JSON round-tripping of `validate_asset_manifest()` across
   PoT atlas packing and fail-closed atlas overflow reporting.
