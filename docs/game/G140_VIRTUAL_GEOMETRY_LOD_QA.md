# G140.21 Virtualized Geometry LOD and Triangle-Budget QA

Integration QA suite in `crates/ef-virtual-geometry/tests/g140_virtual_geometry_lod_qa_tests.rs` exercising the pure-Rust hierarchical meshlet DAG, LOD cut selector, and whole-cluster triangle-budget allocator (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **DAG structure & cluster index bounds** (`dag_build_and_cluster_index_bounds_across_levels`): builds a `MeshletDag` from a procedural `32x32` grid, verifies dense cluster indices via `validate_cluster_index`, checks `clamp_cluster_index_pure` on empty and out-of-range pools, confirms `lod_level <= MAX_LOD_LEVEL`, and asserts monotonic parent/child LOD transitions (`child_lod < lod < parent_lod`).
2. **Deterministic & monotonic LOD cuts** (`lod_cuts_are_deterministic_and_coarser_at_far_distances`): evaluates `select_lod_cut` at near (`z = -12`), mid (`z = -60`), and far (`z = -240`) camera positions, confirming repeat-call `cut_digest` determinism, finite screen-space error, bounded cluster IDs, and non-increasing uncut cluster counts as distance grows.
3. **Whole-cluster triangle-budget enforcement** (`whole_cluster_triangle_budget_enforced_across_lod_cuts`): applies `TriangleBudgetState` and `allocate_triangles_bounded_pure` across live near/mid/far cuts under `256`, `1_024`, and `DEFAULT_TRIANGLE_BUDGET` caps, verifying `drawn <= budget`, exact `accepted + culled == cut.len()`, clean `reset_frame()`, and `MAX_TRIANGLE_BUDGET` clamping on `u64::MAX`.
