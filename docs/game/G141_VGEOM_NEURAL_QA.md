# Wave G141 Virtual Geometry & Neural Render Frontier QA

Targets: `crates/ef-virtual-geometry` and `crates/ef-neural-render-frontier` (branch `feat/g141-vgeom-neural-qa` off `740c4722`).
Scope: test-only and documentation additions (`#![forbid(unsafe_code)]`, zero `Cargo.toml`/`Cargo.lock` edits, zero runtime code changes).

## Added Test Suites

- `crates/ef-virtual-geometry/tests/g141_virtual_geometry_qa.rs` (3 tests)
  - `cluster_dag_bounds_and_lod_monotonicity_hold`: verifies `clamp_lod_level_pure`, `is_lod_transition_monotonic_pure`, `clamp_cluster_index_pure`, `validate_cluster_index`, and `checked_cluster_tris_pure(u32::MAX, u32::MAX)`; builds a `24x24` `MeshletDag` and confirms `64..=128` tris per cluster, monotonic LOD refinement and simplification error, and sphere containment; rejects `NaN`/`INFINITY`/negative radii and invalid procedural grid inputs.
  - `streaming_triangle_budget_and_residency_pool_clamping`: verifies `TriangleBudgetState::new(u64::MAX)` clamps to `MAX_TRIANGLE_BUDGET`, `allocate_triangles_bounded_pure` preserves `new_drawn <= budget` on over-drawn and `u64::MAX` requests, `try_draw_cluster`/`reset_frame` counters hold, and `ClusterResidencyPool` maintains `64 KB` alignment, deterministic LRU eviction, conservation, and `checked_slice_range` overflow rejection.
  - `vgeom_dag_cut_and_showcase_digests_are_deterministic`: confirms `MeshletDag::digest` determinism and sensitivity to geometry height, `LodCutResult::cut_digest` replay parity, and pure-ASCII `run_virtual_geometry_showcase()` JSON round-trip equality.

- `crates/ef-neural-render-frontier/tests/g141_neural_render_qa.rs` (3 tests)
  - `dlss5_semantic_adapter_and_anti_radius_halving_policy`: checks all 8 `Dlss5SemanticClass::ALL` weight profiles stay within `DLSS5_MAX_STYLE_LOCK_BPS`, `is_valid_dvsm_tile_header` rejects `0`, `7`, over-cap, and non-zero KV cache, and `validate_dlss5_adapter_dispatch` rejects `style_lock_bps > DLSS5_MAX_STYLE_LOCK_BPS`, `forbid_spatial_radius_halving = 0`, wrong `tile_width`, and `DVSM_FAST_WEIGHT_ABS_MAX` violations.
  - `non_finite_inputs_fail_closed_across_dvsm_brdf_lss_and_splat`: checks non-finite and degenerate input rejection across `evaluate_dvsm_view`, `CoopVecBrdfMlp::evaluate`, `intersect_ray_lss`, `LssSegment::validate`, and `classify_reservoir_splat`.
  - `dvsm_diffusion_manifest_and_showcase_digests_are_deterministic`: checks `BakedFastWeightMlp::parameter_digest` (`kv_cache_bytes == 0`, seed sensitivity), `DiffusionRelightManifest::manifest_digest` (replay parity and seed sensitivity), and pure-ASCII `run_neural_frontier_showcase()` JSON round-trip equality.

## Real Non-Blocking Gaps Observed

1. **No standalone NRC or NTC modules in `ef-neural-render-frontier`**:
   - This crate implements `DLSS 5` semantic material weighting (`dlss5_semantic_adapter.rs`), zero-KV-cache `TTB-DVSM` fast-weight MLPs (`dvsm.rs`), `8DNA` cooperative-vector neural BRDF (`coop_vec_mlp.rs`), `DiffusionRenderer` manifests (`diffusion_renderer.rs`), LSS hair/hosiery primitives (`lss.rs`), and multi-layer reservoir splatting. Neural Radiance Cache (NRC) and Neural Texture Compression (NTC) policy guards are not present in this crate.

## Verification Results

Commands executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-virtual-geometry -p ef-neural-render-frontier -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-virtual-geometry -p ef-neural-render-frontier --all-targets -- -D warnings`: PASS (0 warnings, `0.89s`)
- `cargo test -j 2 --offline --locked -p ef-virtual-geometry -p ef-neural-render-frontier --lib --tests`: PASS (`61/61`)
  - `ef-virtual-geometry`: `29/29` (`lib`: 19, `cluster_lod_and_triangle_budget_bounds_tests`: 2, `g140_virtual_geometry_audit_tests`: 2, `g140_virtual_geometry_lod_qa_tests`: 3, `g141_virtual_geometry_qa`: 3)
  - `ef-neural-render-frontier`: `32/32` (`lib`: 19, `bevy_plugin_tests`: 0, `g127_dlss5_semantic_adapter_tests`: 3, `g140_neural_render_frontier_audit_tests`: 4, `g140_neural_render_frontier_qa_tests`: 3, `g141_neural_render_qa`: 3)
