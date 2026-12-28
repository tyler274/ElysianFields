# G140.371 Audit: `avian-avbd-cloth`

- Scope: `crates/avian-avbd-cloth/src/` (branch `feat/g140-avian-avbd-cloth-audit` off `b0a091c8`)
- Dependencies / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; zero new duplicate hash helpers.

## Findings and Fixes

1. **AVBD solver caps & NaN/Inf sanitization (`crates/avian-avbd-cloth/src/avbd.rs`)**
   - Added `MAX_CLOTH_GRID_VERTICES = 65_536` and `MAX_AVBD_ITERATIONS = 256` (re-exported from `lib.rs`).
   - Hardened `AvbdSolver::grid_panel` with `cols.checked_mul(rows)` overflow guard, `MAX_CLOTH_GRID_VERTICES` cap, and finiteness/non-negativity validation on `stretch_stiffness` and `bend_stiffness`.
   - Added `sanitize_nonneg_f32` and `sanitize_range_f32` helpers and applied them in `DistanceConstraint::new`, `DihedralBendConstraint::new`, `PinConstraint::al_pin`, `AvbdSolver::step`, and `sync_velocities_after_projection` so `NaN`/`Inf` parameters cannot poison `lambda`, `penalty`, or `damp` (note `f32::NAN.clamp(...)` returns `NaN` in Rust).
   - Clamped `AvbdSolver::step` `dt` to `[1e-5, 0.25]` (preventing `1.0 / h2` overflow on subnormal `dt`), capped `iterations` to `1..=MAX_AVBD_ITERATIONS`, and guarded `wrap_angle` against non-finite inputs.
2. **Jiggle chain hang/DoS & NaN guards (`crates/avian-avbd-cloth/src/jiggle.rs`)**
   - Added `MAX_JIGGLE_SUBSTEPS = 128` (re-exported from `lib.rs`) and `finite_nonneg_f32`.
   - Guarded `SoftTissueCage::preserve_volume` against `NaN` `stiffness` before `.clamp(0.0, 1.0)`.
   - Hardened `SoftTissueJiggleChain::step` to cap `max_timestamp_gap_secs` to `<= 1.0` (falling back to `MAX_TIMESTAMP_GAP_SECS`), clamp `fixed_dt` to `[1e-4, 0.1]` (falling back to `DEFAULT_FIXED_DT`), reset non-finite/negative accumulators, and bound the substep loop to `MAX_JIGGLE_SUBSTEPS`.
   - Guarded `linear_stiffness`, `linear_damping`, `angular_stiffness`, `angular_damping`, `mass`, and `inertia` against non-finite values in `step_fixed`.
3. **OGC projection cap & NaN guards (`crates/avian-avbd-cloth/src/ogc.rs`)**
   - Added `MAX_OGC_PROJECTION_ITERATIONS = 64` (re-exported from `lib.rs`) and `sanitize_friction`.
   - Guarded `friction` across all four `OgcObstacle::query_point` arms and `trust_region_fraction`/`min_trust_region` in `compute_displacement_bounds` against `NaN`/`Inf`, and capped `projection_iterations` to `1..=MAX_OGC_PROJECTION_ITERATIONS`.
4. **Garter strap sample cap (`crates/avian-avbd-cloth/src/garter_strap.rs`)**
   - Added `MAX_STRAP_SAMPLES = 1_024` (re-exported from `lib.rs`) and clamped `evaluate_centerline` sample count to `8..=MAX_STRAP_SAMPLES`.
5. **Plugin substep cap & GPU layout overflow safety (`crates/avian-avbd-cloth/src/plugin.rs`)**
   - Added `MAX_AVBD_SUBSTEPS = 32` (re-exported from `lib.rs`), clamped `config.substeps` to `1..=MAX_AVBD_SUBSTEPS`, guarded `config.fixed_dt` against non-finite values, switched `vertex_count as u32` to `u32::try_from(...).unwrap_or(u32::MAX)`, and switched `stride_bytes * element_count` to `saturating_mul`.
6. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 8 `src/*.rs` files are pure ASCII with zero restricted path/token leaks and zero production `.unwrap()`/`.expect()`/`panic!`.
   - All zero-escape `#[cfg(kani)]` harnesses in `src/formal_proofs.rs` (5) and `src/wet_hosiery_coupling.rs` (3) remain intact.

## Tests Added

- `crates/avian-avbd-cloth/tests/g140_avian_avbd_cloth_audit_tests.rs` (3 tests):
  - `avbd_grid_panel_caps_vertex_count_and_rejects_non_finite_stiffness`
  - `avbd_step_sanitizes_nan_params_and_caps_iterations`
  - `jiggle_ogc_and_strap_guard_nan_and_iteration_caps`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p avian-avbd-cloth -- --check`: PASS
- `cargo clippy -j 2 -p avian-avbd-cloth --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 10.50s)
- `cargo test -j 2 -p avian-avbd-cloth --lib --test g140_avian_avbd_cloth_audit_tests --test g140_avian_avbd_cloth_qa_tests --test formal_property_tests --test wet_hosiery_coupling_tests --test avbd_ogc_jiggle_tests --offline --locked`: PASS (24/24: lib 0/0 [0.00s], `avbd_ogc_jiggle_tests` 10/10 [0.07s], `formal_property_tests` 5/5 [0.01s], `g140_avian_avbd_cloth_audit_tests` 3/3 [0.00s], `g140_avian_avbd_cloth_qa_tests` 3/3 [0.01s], `wet_hosiery_coupling_tests` 3/3 [0.00s]; build 1m 29s)
- `python3 scripts/check_wall.py`: PASS (`3314 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
