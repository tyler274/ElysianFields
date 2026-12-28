# Wave G142 Virtual Geometry and Neural Frontier QA (`DAB-3012`)

Targeted QA audit of `ef-virtual-geometry` and `ef-neural-render-frontier` on
branch `feat/g142-vgeom-neural-frontier-qa` (base `a48193a7`). Zero
`Cargo.toml`, `Cargo.lock`, or production source files were modified; zero
blocking bugs were uncovered.

## New Test Suites

1. `crates/ef-virtual-geometry/tests/g142_vgeom_dag_qa.rs`
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `dag_validator_rejects_broken_links_non_monotonic_lod_and_bad_roots`:
     exercises empty clusters, `level_count == 0` and `> MAX_DAG_LEVELS`, dense
     ID mismatch, illegal tail cluster on non-LOD-0 parent, OOB child ID,
     self-loop / non-decreasing LOD edge, non-monotonic simplification error,
     missing reciprocal parent link, root with `parent_error = Some(...)`, and
     mismatched `root_ids`/`leaf_ids`.
   - `residency_pool_lru_eviction_order_and_zero_capacity_guard`: verifies zero
     capacity rejection, frame-tracked LRU eviction (`touch 0` keeps `0` resident
     when `3` forces eviction), `CLUSTER_PAGE_BYTES` alignment, conservation,
     and invalid payload size rejections (`0`, `> CLUSTER_PAGE_BYTES`).
   - `dag_cut_rejects_bad_sse_and_conserves_leaf_triangles`: checks exact
     `leaf_triangle_count()` equality against grid triangles and rejects `0.0`,
     `-1.0`, `NaN`, `INFINITY`, and `NEG_INFINITY` SSE thresholds.

2. `crates/ef-neural-render-frontier/tests/g142_neural_frontier_qa.rs`
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `dvsm_config_bounds_and_extreme_finite_rays_stay_bounded`: verifies exact
     max config (`DVSM_MAX_HIDDEN_DIM`, `DVSM_MAX_LAYERS`), non-finite /
     non-positive `max_radiance` and non-zero `kv_cache_bytes` rejection, empty
     `scene_id` rejection, and finite bounded output on extreme ray coordinates.
   - `dlss5_adapter_rejects_invalid_class_and_non_finite_fast_weights`: checks
     `semantic_class_profile` out-of-range returns `None`, tile packing rejects
     empty / misaligned / `NaN` / `+-INFINITY` values, and dispatch rejects
     invalid class ID and mismatched tile counts.
   - `coop_vec_brdf_and_splat_config_extreme_boundaries`: verifies deterministic
     bounded `[0.0, 1.0]` RGB across all `MaterialFibreKind::ALL` at extreme
     finite denier/stretch and grazing angles, plus non-finite / out-of-range
     `MultiLayerReservoirSplatConfig` rejections.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-virtual-geometry -p ef-neural-render-frontier -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-virtual-geometry -p ef-neural-render-frontier --all-targets -- -D warnings`: pass
- `cargo test -j 2 --offline --locked -p ef-virtual-geometry -p ef-neural-render-frontier --lib --tests`: pass (`67/67` total, `0` failed, `0` ignored)
  - `ef-neural-render-frontier`: `35/35` (lib `19`, `bevy_plugin_tests` `0`, `g127_dlss5_semantic_adapter_tests` `3`, `g140_neural_render_frontier_audit_tests` `4`, `g140_neural_render_frontier_qa_tests` `3`, `g141_neural_render_qa` `3`, `g142_neural_frontier_qa` `3`)
  - `ef-virtual-geometry`: `32/32` (lib `19`, `cluster_lod_and_triangle_budget_bounds_tests` `2`, `g140_virtual_geometry_audit_tests` `2`, `g140_virtual_geometry_lod_qa_tests` `3`, `g141_virtual_geometry_qa` `3`, `g142_vgeom_dag_qa` `3`)
- `python3 scripts/check_wall.py`: pass (`3658 file(s) scanned, 0 violations`)
