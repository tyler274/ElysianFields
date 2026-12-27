# Formal Verification Report: Physics and Hosiery (G98 / DAB-1876)

## 1. Summary

This document records the bounded Kani formal-verification harnesses and exhaustive deterministic property tests added for `avian-avbd-cloth` and `bevy-wesl-hosiery`.

- **Total new Kani harnesses**: 10 (5 in `avian-avbd-cloth`, 5 in `bevy-wesl-hosiery`).
- **Proof escape count**: 0 (no assumption predicates, stubs, external bodies, or placeholder proofs anywhere in code or comments).
- **Unsafe code posture**: `#![forbid(unsafe_code)]` preserved on both crates.
- **Target portability**: Pure ASCII, `wasm32-unknown-unknown` clean, zero `Cargo.toml` or `Cargo.lock` modifications.
- **Clean-room status**: Zero proprietary IP names inside either crate.

## 2. Harness Inventory

### 2.1 `crates/avian-avbd-cloth/src/formal_proofs.rs`

All symbolic domains are constructed via explicit integer-to-float scaling and clamping.

| # | Harness | Model / Function | Proved Invariant |
| --- | --- | --- | --- |
| 1 | `verify_avbd_3x3_spd_solve_finite_and_bounded` | `avbd_solve_3x3_spd_f64`, `avbd_det_3x3_f64` | For diagonally dominant symmetric matrices spanning stiffness decades `1e2` to `1e7` (1e5 ratio), determinant is strictly positive and finite, Cramer's-rule solution exists and is finite, and every component satisfies the Ahlberg-Nilson-Varah infinity-norm bound. |
| 2 | `verify_avbd_newton_step_clamp_bounded` | `avbd_clamp_newton_step_f64` | Clamped Newton displacement components remain finite, bounded by `[-max_step, max_step]`, and squared Euclidean norm stays within `max_step^2` (up to `1e-12` rounding slack). |
| 3 | `verify_ogc_capsule_non_penetration` | `ogc_project_capsule_radius_f32` | Post-projection capsule radial distance is finite and `>= radius + offset + extra_offset`; signed distance after projection is `>= 0.0`; points already outside the shell are unchanged; projection is idempotent. |
| 4 | `verify_skindentation_trough_and_bulge_bounds` | `skindentation_profile_from_kernel` | Signed trough displacement is finite and in `[-max_depth, 0.0]`; trough depth is in `[0.0, max_depth]`; flanking bulge is finite and in `[0.0, max_depth * (bulge_ratio / spread)]`; trough and bulge have disjoint support; values outside `1 + spread` are zero. |
| 5 | `verify_jiggle_120hz_implicit_euler_energy_monotonicity` | `implicit_euler_energy_step_f64` | At fixed `dt = 1/120 s` with zero external acceleration, system determinant is finite and `>= 1.0`, next state and energies are finite and non-negative, dissipation identity is `>= 0.0`, and `energy_after <= energy_before + 1e-9 * (energy_before + 1.0)`. |

### 2.2 `crates/bevy-wesl-hosiery/src/formal_proofs.rs`

All symbolic domains are constructed via explicit integer-to-float scaling and clamping. Harnesses 4 and 5 invoke the production evaluators `evaluate_wetness_albedo` and `evaluate_parallax_uv_offset` directly.

| # | Harness | Model / Function | Proved Invariant |
| --- | --- | --- | --- |
| 6 | `verify_beer_lambert_optical_depth_and_bound_monotonic` | `beer_lambert_optical_depth`, `beer_lambert_rational_bound` | Optical depth is finite and non-negative, monotonically non-decreasing in both denier (`[5, 80]`) and thickness; rational upper bound `1 / (1 + tau)` lies in `[0.0, 1.0]` and is monotonically non-increasing; zero extinction yields `1.0`. |
| 7 | `verify_beer_lambert_opacity_complement_unit_interval` | `clamp_unit_transmittance`, `clamp_unit_opacity` | Clamped transmittance and complementary opacity lie in `[0.0, 1.0]`, satisfy `t + o == 1.0` within `1e-6`, and obey inverse monotonicity. |
| 8 | `verify_compression_bunching_finite_and_bounded` | `compression_bunching_from_ripple` | Compression factor is finite and in `[0.0, 0.65]` (subset of `[0.0, 1.0]`); wrinkle slope magnitude is `<= 0.182` (`<= 1.0`); excess opacity boost is in `[0.0, 0.4225]` (`<= 1.0`); values are monotonically non-increasing in `area_stretch` and return to rest at `area_stretch >= 1.0`. |
| 9 | `verify_wetness_darkening_monotonic_unit_interval` | `evaluate_wetness_albedo` (production) | Dry mode preserves albedo unchanged; wet mode keeps every diffuse RGB channel finite and in `[0.0, 1.0]`, monotonically non-increasing with wetness, and floored at `0.36 * base`; sheen multiplier is monotonic in `[1.0, 1.18]`; transmittance multiplier is monotonic in `[0.72, 1.0]`. |
| 10 | `verify_abyssal_parallax_uv_offset_and_reduced_motion_clamp` | `evaluate_parallax_uv_offset` (production), `abyssal_effective_time` | UV parallax offsets remain strictly finite even at `view_ts.z == 0.0` and obey `|o_i| <= (|v_i| / 0.12) * layer_depth * parallax_depth`; zero depth yields `[0.0, 0.0]`; `REDUCED_MOTION` clamps effective animation time magnitude by `ABYSSAL_REDUCED_MOTION_SCALE` (`0.35`). |

## 3. Exhaustive Deterministic Property Tests

Standard `cargo test` suites cover both the model helpers and live production entrypoints across hundreds to thousands of deterministic grid combinations:

- `crates/avian-avbd-cloth/tests/formal_property_tests.rs`:
  - `avbd_3x3_spd_grid_finite_and_bounded_under_extreme_stiffness_ratios` (`>= 1000` SPD solves across stiffness ratios up to `1e5`)
  - `avbd_newton_step_clamp_and_live_solver_extreme_ratio_stability` (step clamp grid plus live `AvbdSolver` 30-step `1e7`/`1e2` coupled run)
  - `ogc_capsule_non_penetration_exhaustive_grid_and_live_projection` (`>= 600` parameter combinations plus live `OgcSolver` 3D lattice projection including centerline points)
  - `skindentation_trough_and_bulge_bounds_grid_and_live_rig` (`>= 3000` kernel combinations plus live `GarterStrapRig` buffer check)
  - `jiggle_120hz_implicit_euler_energy_monotone_grid_and_live_chain` (1200 oscillator states plus 240-step live `SoftTissueJiggleChain` decay check)
- `crates/bevy-wesl-hosiery/tests/formal_property_tests.rs`:
  - `beer_lambert_transmittance_and_opacity_grid_monotonic` (`>= 2000` live `evaluate_transmittance` and `evaluate_opacity` checks including `exp(-tau) <= 1/(1+tau)`)
  - `compression_bunching_grid_finite_and_bounded` (`>= 400` live `evaluate_compression_bunching` equivalence and bound checks)
  - `wetness_darkening_grid_monotonic_and_unit_bounded` (255 live `evaluate_wetness_albedo` monotonicity checks)
  - `abyssal_parallax_uv_offset_and_reduced_motion_grid` (2400 live `evaluate_parallax_uv_offset` checks plus 20-step `evaluate_abyssal_layer_sample` `REDUCED_MOTION` comparison)

## 4. Zero-Escape Audit & Gate Commands

Verified via:

```bash
cargo fmt -p avian-avbd-cloth -p bevy-wesl-hosiery -- --check
cargo clippy --offline -j 2 -p avian-avbd-cloth -p bevy-wesl-hosiery --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p avian-avbd-cloth -p bevy-wesl-hosiery
cargo test --offline -j 2 -p avian-avbd-cloth -p bevy-wesl-hosiery
python3 scripts/check_proof_ratchet.py --json
```

Ratchet baseline files (`formal/proof-ratchet.json`, `formal/tcb-ratchet.json`) remain untouched by this task; observed `kani_harnesses` increases monotonically from 38 to 48 with 0 escapes and 0 regressions.
