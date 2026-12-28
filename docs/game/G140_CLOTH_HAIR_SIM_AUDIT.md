# G140.402 Audit: `ef-cloth-hair-sim`

- Scope: `crates/ef-cloth-hair-sim/src/` (branch `feat/g140-cloth-hair-sim-audit` off `e3cf75e6`)
- Dependencies / shaders / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; embedded `.wgsl`/`.wesl` shaders untouched; zero new duplicate hash helpers.

## Findings and Fixes

1. **Substep & iteration upper bounds (`crates/ef-cloth-hair-sim/src/{hair,cloth,bevy_plugin,lib}.rs`)**
   - Added and re-exported `MAX_SUBSTEPS = 64` in `hair.rs` / `lib.rs`.
   - Enforced `1..=MAX_SUBSTEPS` in `HairSolver::step` and `ClothSolver::step` (previously rejected only `0`, allowing unbounded DoS loops on extreme `substeps`).
   - Clamped `sim.hair_iterations` to `1..=MAX_SUBSTEPS` in `bevy_plugin::step_cloth_hair_fixed`.
2. **Capsule SDF overflow guards (`crates/ef-cloth-hair-sim/src/hair.rs`)**
   - Guarded `ab_len_sq.is_finite()` and `dist_sq.is_finite()` in `BodyCapsule::project_point` and `BodyCapsule::signed_distance` so extreme coordinates (causing `dot3` to overflow to `f32::INFINITY`) cannot produce `NaN` via `inf / inf`.
3. **Hosiery optical NaN/Inf guards (`crates/ef-cloth-hair-sim/src/hosiery.rs`)**
   - Guarded `u = u_in / sx` and `v = v_in / sy` against non-finite overflow in `evaluate_fishnet_coverage` before `rem_euclid`.
   - Guarded `smoothstep` against non-finite `span` or `x` (previously `NaN.clamp(0.0, 1.0)` returned `NaN`).
   - Switched `depth += 1` in `delimiters_balanced` to `saturating_add(1)`.
4. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 7 `src/*.rs` files are 100% pure ASCII with zero `.unwrap()`, `.expect()`, `panic!`, `unsafe`, or restricted path/token leaks.
   - Zero-escape `#[cfg(kani)]` harnesses in `src/hosiery_and_ipc_stability_bounds.rs` (2) remain intact.

## Tests Added

- `crates/ef-cloth-hair-sim/tests/g140_cloth_hair_sim_audit_tests.rs` (2 tests):
  - `cloth_and_hair_reject_substeps_above_cap`
  - `capsule_and_hosiery_stay_finite_on_extreme_inputs`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked` (default features):
- `cargo fmt -p ef-cloth-hair-sim -- --check`: PASS
- `cargo clippy -j 2 -p ef-cloth-hair-sim --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.17s)
- `cargo test -j 2 -p ef-cloth-hair-sim --lib --test g140_cloth_hair_sim_audit_tests --test g140_cloth_hair_sim_qa_tests --test hosiery_and_ipc_stability_bounds_tests --test hair_cloth_hosiery --offline --locked`: PASS (20/20: lib 0/0 [0.00s], `g140_cloth_hair_sim_audit_tests` 2/2 [0.00s], `g140_cloth_hair_sim_qa_tests` 4/4 [0.01s], `hair_cloth_hosiery` 11/11 [0.01s], `hosiery_and_ipc_stability_bounds_tests` 3/3 [0.00s]; build 3.34s)
- `python3 scripts/check_wall.py`: PASS (`3345 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
