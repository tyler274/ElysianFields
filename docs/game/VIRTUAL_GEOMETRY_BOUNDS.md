# Virtual Geometry Cluster LOD and Triangle Budget Bounds

Pure-integer, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-virtual-geometry/src/cluster_lod_and_triangle_budget_bounds.rs`.

## Invariants

- **Monotonic LOD clamping**: `MAX_LOD_LEVEL` derived from `MAX_DAG_LEVELS - 1` (`15`). `is_lod_transition_monotonic_pure` enforces `child_level <= parent_level <= MAX_LOD_LEVEL`.
- **Cluster index bounds**: `clamp_cluster_index_pure` returns `None` on empty pools and `Some(idx < cluster_count)` otherwise; `validate_cluster_index` fails closed with typed errors.
- **Whole-cluster triangle budget**: `allocate_triangles_bounded_pure` and `TriangleBudgetState::try_draw_cluster` enforce `drawn <= budget <= MAX_TRIANGLE_BUDGET` (`50_000_000`) and cull whole clusters rather than overflowing headroom.
- **Canonical constant reuse**: re-exports `MIN_CLUSTER_TRIS` / `MAX_CLUSTER_TRIS` for integer budgeting.

## Proof Harnesses

- `kani_lod_level_and_cluster_index_bounds` (unconditional, zero assumption escapes)
- `kani_triangle_budget_clamping_never_exceeds_budget` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-virtual-geometry -- --check`
- `cargo clippy -j 2 -p ef-virtual-geometry --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-virtual-geometry --offline --locked`
- `cargo test -j 2 -p ef-virtual-geometry --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
