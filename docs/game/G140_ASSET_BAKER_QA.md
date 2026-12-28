# G140 Asset Baker Deterministic Bake and Manifest QA

Integration QA suite added at
`crates/ef-asset-baker/tests/g140_asset_baker_qa_tests.rs` exercising
`ef-asset-baker` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Config Validation & Deterministic Layered Art Baking**:
   - Verifies `AssetBakeConfig::validate` rejects zero art dimensions,
     non-finite `vrm_scale`, and zero `sample_rate_hz`.
   - Confirms repeated `bake_layered_key_art` calls yield identical outputs.
2. **Manifest SHA-256, Monotonic LOD & Byte-Budget Bounds**:
   - Checks `validate_sha256_lower_hex` rejects wrong length and uppercase hex.
   - Exercises `validate_lod_tris_chain` (`1..=5` levels, ceiling
     `<= 250_000`, non-increasing), overflow-safe
     `checked_accumulate_bytes_pure`, `validate_manifest_entries`, and
     deterministic `digest_manifest_assets`.
3. **Deterministic Set Production Bake**:
   - Confirms repeated `bake_set_production_assets` runs in isolated temp
     directories produce identical `bake_hash`, `total_bytes`, and `cards_baked`.
