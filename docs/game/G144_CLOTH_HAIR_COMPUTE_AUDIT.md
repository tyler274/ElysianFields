# G144 Cloth, Hair, and Compute Audit (`DAB-3105`)

Scope: `[G144.14]` deep audit and targeted fixes across `avian-avbd-cloth`,
`ef-cloth-hair-sim`, and `ef-gpu-cloth-hair-compute`. Zero `Cargo.toml`,
`Cargo.lock`, or rules files modified.

## Production Fixes

1. **`crates/avian-avbd-cloth/src/avbd.rs`**
   - Sanitized `self.masses[i]` with `sanitize_nonneg_f32` and guarded
     `self.external_forces[i]` / `self.params.gravity` / `cand_target` in
     `AvbdSolver::step` so non-finite forces, gravity, or infinite mass cannot
     poison warm-started `self.positions[i]`.
   - Sanitized `cfg.barrier_weight` with `sanitize_nonneg_f32` in the OGC
     barrier term.
   - Guarded distance and dihedral outer dual multiplier / penalty updates with
     `residual.is_finite()` so a single degenerate state cannot corrupt duals.
   - Writeback fallback restores finite `prev_positions[i]` (else `Vec3::ZERO`)
     if a candidate position is non-finite.
2. **`crates/avian-avbd-cloth/src/ogc.rs`**
   - Added `sanitize_nonneg_finite` and applied it across all 4 `OgcObstacle`
     variants in `query_point` alongside finite checks on `point`, obstacle
     coordinates, and `signed_distance` (returns `None` on non-finite query).
   - Fixed `OgcSolver::clamp_displacements` to restore `prev_positions[i]` when
     `positions[i]` is non-finite instead of skipping it silently.
   - Hardened `closest_point_on_segment` and `closest_point_on_triangle` against
     non-finite inputs, `ab_sq` overflow, and degenerate/non-finite denominators.
3. **`crates/avian-avbd-cloth/src/jiggle.rs`**
   - Hardened `SoftTissueNode::new` against non-finite/infinite `offset`, `root`,
     and `mass` (keeping `mass` and `inertia` strictly finite and positive).
   - Fixed `SoftTissueCage::preserve_volume` to skip non-finite `rest_volume`,
     vertex positions, constraint residual `c`, or `lambda`.
   - Hardened `SoftTissueJiggleChain::total_mechanical_energy` to sanitize
     stiffness/mass/inertia and skip non-finite node state, returning finite
     non-negative energy.
4. **`crates/ef-cloth-hair-sim/src/hair.rs`**
   - Hardened `BodyCapsule::signed_distance` to sanitize `radius` with
     `if self.radius.is_finite() { self.radius.max(0.0) } else { 0.0 }`.

`crates/ef-gpu-cloth-hair-compute` passed audit with zero production defects
found (existing float sanitization, checked buffer sizing, parity tolerances,
and zero-leak arena teardown are sound).

## Regression Suites Added (`#![forbid(unsafe_code)]`)

- `crates/avian-avbd-cloth/tests/g144_avbd_cloth_audit_qa.rs` (3 tests)
- `crates/ef-cloth-hair-sim/tests/g144_cloth_hair_audit_qa.rs` (2 tests)
- `crates/ef-gpu-cloth-hair-compute/tests/g144_cloth_hair_compute_audit_qa.rs` (2 tests)

## Verification Gates

Run offline (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`) inside the project
Nix dev shell:

- `cargo fmt -p avian-avbd-cloth -p ef-cloth-hair-sim -p ef-gpu-cloth-hair-compute -- --check`
- `cargo clippy -j 2 --offline --locked -p avian-avbd-cloth -p ef-cloth-hair-sim -p ef-gpu-cloth-hair-compute --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p avian-avbd-cloth -p ef-cloth-hair-sim -p ef-gpu-cloth-hair-compute --lib --tests`
- `python3 scripts/check_wall.py`
- Clean-room scan across all modified and added files.
