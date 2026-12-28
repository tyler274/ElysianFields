# `ef-neural-render-frontier` Budgets and Shader Parity QA

Integration QA summary for `crates/ef-neural-render-frontier/tests/g140_neural_render_frontier_qa_tests.rs`.

## Verified Contracts

- **`TTB-DVSM` zero-KV-cache and fast-weight budgets**: enforces `kv_cache_bytes == 0` (`KvCacheForbidden` otherwise), bounded `hidden_dim` (`1..=DVSM_MAX_HIDDEN_DIM`), bounded `layer_count` (`1..=DVSM_MAX_LAYERS`), finite positive `max_radiance`, and deterministic finite clamped evaluation across repeated runs.
- **`DLSS 5` semantic table and `ef-shader-lab` dispatch parity**: checks all 8 semantic classes (`0..=7`) fit within `DLSS5_MAX_STYLE_LOCK_BPS`, `COOP_VEC_TILE_WIDTH`-aligned (`8`) 16-byte-slot fast-weight packing (`byte_len % 16 == 0`), `DVSM_FAST_WEIGHT_ABS_MAX` rejection, uniform tile-count matching, and fail-closed rejection when `forbid_spatial_radius_halving` is disabled. (Separate NRC/NTC compression crates live outside `ef-neural-render-frontier`.)
- **Manifest, cooperative-vector BRDF, and reservoir splat parity**: verifies `DiffusionRelightManifest` carries all 5 required G-buffer channels and all 4 forward relight passes, `CoopVecBrdfMlp::evaluate` stays deterministic and non-negative finite across all 4 `MaterialFibreKind` archetypes, `MultiLayerReservoirSplatConfig` classifies foreground/midground/disocclusion cleanly and rejects inverted thresholds, and `run_neural_frontier_showcase()` is deterministic.
