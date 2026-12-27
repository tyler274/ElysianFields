# DLSS 5 Semantic Material & TTB-DVSM Fast-Weight Adapter

Zero-Bevy, `wasm32`-clean host adapter in
`crates/ef-neural-render-frontier/src/dlss5_semantic_adapter.rs` directly
reusing `ef_shader_lab::dlss5_neural_pt` constants and validators (zero
duplicate shaders or enum drift).

## Contracts

1. **Semantic Material Class Table (`0..=7`)**
   - `Dlss5SemanticClass` & `SEMANTIC_CLASS_WEIGHT_TABLE`: `default`, `skin`,
     `hosiery`, `velvet`, `satin`, `clear_vinyl`, `gemstone`, `foil` with
     integer BPS weights (`0..=10_000`) aligned to `ef-shader-lab`.

2. **`TTB-DVSM` Zero-KV-Cache `8DNA` Tile Packer**
   - `pack_dvsm_fast_weight_tiles` enforces `kv_cache_bytes == 0`, tile count
     multiple of `COOP_VEC_TILE_WIDTH` (`8`), 16-byte slot alignment, and
     bounded finite coefficients (`abs() <= 2.0`).

3. **Dispatch Policy Validation**
   - `validate_dlss5_adapter_dispatch` checks 64-byte uniform ABI alignment,
     artist style-lock BPS bounds, explicit ban on spatial radius halving
     (`forbid_spatial_radius_halving == 1`), and exact tile count parity with
     `Dlss5NeuralRadianceUniforms::num_fast_weight_tiles`.

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_dvsm_tile_pack_zero_kv_and_16b_aligned` (zero assumption escapes)
- `proof_semantic_class_table_and_style_lock_exact` (zero assumption escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-neural-render-frontier -- --check`
- `cargo clippy -p ef-neural-render-frontier --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-neural-render-frontier --offline --locked`
- `cargo test -p ef-neural-render-frontier --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
