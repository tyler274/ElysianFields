# G140 Avian AVBD Cloth QA Report

## Scope

- Crate: `avian-avbd-cloth`
- Owned test file: `crates/avian-avbd-cloth/tests/g140_avian_avbd_cloth_qa_tests.rs`
- Owned doc file: `docs/game/G140_AVIAN_AVBD_CLOTH_QA.md`
- Source edits: none

## Verified Invariants

1. **AVBD Solver Validation, Bounds, and Stability**
   - Verified `AvbdSolver::grid_panel` rejects invalid grid dimensions (`< 2`), zero/negative/
     non-finite spacing, and negative/non-finite vertex mass with `AvbdError::InvalidParameter`,
     while accepting `vertex_mass == 0.0` (static vertices) and stepping finitely.
   - Verified `rebuild_topology()` rejects out-of-bounds constraint vertex indices with
     `AvbdError::VertexIndexOutOfBounds`.
   - Verified `AvbdSolver::step` ignores `0.0`, negative, `NaN`, and `+/-Inf` timesteps without
     mutating positions, and stays finite, pin-exact, and validly graph-colored over 60 fixed
     steps against an `OgcObstacle::Plane` with degenerate normal and out-of-range parameters.
2. **Soft-Tissue Jiggle and 6-DOF Descriptor Safety**
   - Verified `SpringJoint6DofDescriptor::validate` rejects non-finite, negative, zero-mass, and
     inverted limit bounds.
   - Verified `SoftTissueJiggleChain` ignores out-of-bounds and non-finite velocity impulses,
     monotonically decays mechanical energy over 120 Hz fixed substeps, and triggers a clean
     rest reset on negative, non-finite, or hitch-gap (`> 100 ms`) timesteps.
3. **Wetness Coupling and OGC Contact Bounds**
   - Verified `compute_wet_effective_mass_kg`, `compute_wet_jiggle_damping`,
     `compute_garter_tension_n`, and `compute_skindentation_depth_m` stay finite and strictly
     bounded under `NaN`, `+/-Inf`, negative, and `f32::MAX` inputs.
   - Verified `OgcObstacle::Sphere::query_point` at the exact center returns a finite unit
     normal, clamped friction, and exact negative signed distance.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p avian-avbd-cloth -- --check`
- `cargo clippy -j 2 -p avian-avbd-cloth --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p avian-avbd-cloth --offline --locked`
- `cargo test -j 2 -p avian-avbd-cloth --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
