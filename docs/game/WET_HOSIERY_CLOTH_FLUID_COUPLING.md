# Wetness-Coupled Hosiery Skindentation, Garter Tension, and Fluid Runoff

## Overview

This bridge couples zero-Bevy `bevy_weather_core::CharacterWetnessState` into
both `avian-avbd-cloth` and `avian-fluid-sim`, keeping both crates
`#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly bounded against
hostile non-finite (`NaN`, `Inf`, `-Inf`) inputs.

`bevy-weather-core` is referenced via internal workspace path dependency
(`bevy-weather-core = { path = "../bevy-weather-core" }`) using default
zero-Bevy features so no extra runtime dependencies or external crates are
introduced.

## 1. Cloth, Garter Tension & Skindentation Coupling (`avian-avbd-cloth`)

Module: `crates/avian-avbd-cloth/src/wet_hosiery_coupling.rs`

Inputs come from `wetness.sanitized()` weighted into a stocking saturation
scalar in `[0.0, 1.0]`:

- `stocking_saturation = clamp(0.45 * skirt_hem_wetness + 0.35 * bodice_wicking_level + 0.20 * ground_puddle_wetness, 0.0, 1.0)`

Pure scalar response equations (all guarded by `clamp_finite`):

1. **Wet Effective Mass (`compute_wet_effective_mass_kg`)**:
   - `dry_mass = clamp(dry_mass_kg, 0.001, 100.0)`
   - `effective_mass_kg = clamp(dry_mass * (1.0 + sat * gain), dry_mass, 300.0)`
   - Guarantees strict positivity and monotonic increase with saturation.
2. **Wet Jiggle Damping (`compute_wet_jiggle_damping`)**:
   - `base = clamp(base_damping, 0.05, 4.0)`
   - `jiggle_damping = clamp(base + sat * add, base, 8.0)`
   - Calms light bounce into heavier soaked motion.
3. **Wet Skin-Clinging Friction**:
   - Adds capillary film adhesion (`wet_skin_cling_friction_gain`, default
     `0.58`) on top of `base_skin_friction` (`0.35`), clamped to `[0.0, 8.0]`.
4. **Garter-Strap Elastic Creep & Tension Ceiling (`compute_garter_tension_n`)**:
   - Elastic modulus softens smoothly under wet creep:
     `garter_elastic_modulus_scale = clamp(1.0 - sat * max_wet_elastic_creep, 0.5, 1.0)`.
   - Downward wet fabric load increases tension monotonically while enforcing a
     hard ceiling `ceiling_n` (default `18.0 N`, clamped to `[0.5, 50.0]`):
     `raw = base * (1.0 + 0.35 * load + 0.45 * sat * (0.65 + 0.35 * load))`.
5. **Clamped Skindentation Depth (`compute_skindentation_depth_m`)**:
   - `tension_norm = clamp(tension / ceiling, 0.0, 1.0)`
   - `skindent_depth_m = clamp(base * (0.55 + 0.85 * tension_norm) + sat * max_d * 0.25, 0.0, max_d)`
   - Applied directly to `SkindentationContactBuffer` via
     `apply_wet_skindentation_scale`, updating per-vertex `trough_depth`,
     `bulge_weight`, `pressure`, and buffer aggregates (`peak_pressure`,
     `max_trough_depth`, `max_bulge_weight`, `net_volume_delta_estimate`).

### Formal Kani Harnesses (`WET_HOSIERY_KANI_HARNESS_COUNT = 3`)

All three `#[cfg(kani)]` harnesses are unconditional (zero assumption-escape
primitives):

1. `proof_wet_mass_and_damping_always_positive_and_monotonic`
   - Verifies `m_dry >= 0.001`, `m_wet >= m_dry`, `d_dry >= 0.05`, and
     `d_wet >= d_dry` for arbitrary `f32` bit patterns.
2. `proof_garter_tension_respects_ceiling_all_inputs`
   - Verifies finite tension strictly inside `[0.0, safe_ceil]` across all
     inputs.
3. `proof_skindentation_depth_always_clamped`
   - Verifies finite skindentation depth strictly inside `[0.0, safe_max]`
     across all inputs.

## 2. Gravity Rivulet Runoff & Inertial Shedding (`avian-fluid-sim`)

Module: `crates/avian-fluid-sim/src/character_runoff.rs`

Surface water film mass is tracked across five ordered anatomical zones
(`RunoffZone::ALL`):

1. `UpperChest` (`[0.0, 1.38, 0.14]`)
2. `CleavageChannel` (`[0.0, 1.24, 0.17]`)
3. `BodiceHem` (`[0.0, 0.98, 0.15]`)
4. `StockingUpper` (`[0.09, 0.62, 0.08]`)
5. `StockingCuff` (`[0.09, 0.18, 0.05]`)

Per fixed step (`step_character_runoff`):

1. **Replenishment**: Raises retained zone film mass to match authoritative
   `CharacterWetnessState.sanitized()` targets scaled by `full_zone_mass_kg`
   (default `0.04 kg`).
2. **Gravity Rivulet Transport**: Transfers water above
   `retention_film_mass_kg` (default `0.002 kg`) downward between adjacent
   zones at rate `rivulet_flow_rate * (gravity / 9.81) * dt` (capped at `0.5`
   per step).
3. **Inertial Droplet Shedding**: When `|body_accel_mps2|` exceeds
   `shed_accel_threshold_mps2` (default `4.5 m/s^2`), detaches bounded excess
   film mass (up to `max_shed_fraction_per_step = 0.35`) as `ShedDroplet`
   records launched opposite the body acceleration vector plus gravity drop,
   updating `total_shed_mass_kg` and `total_shed_droplets`.

`CharacterRunoffState` exposes `retained_mass_kg()`, `total_liquid_mass_kg()`
(`retained + shed`), and `is_finite_and_non_negative()`.

## 3. Offline Verification Summary

- `cargo fmt -p avian-avbd-cloth -p avian-fluid-sim -- --check`: PASS
- `cargo clippy --offline -j 2 -p avian-avbd-cloth -p avian-fluid-sim --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p avian-avbd-cloth -p avian-fluid-sim`: PASS
- `cargo test --offline -j 2 -p avian-avbd-cloth -p avian-fluid-sim -- --nocapture`: PASS (26 passed, 0 failed, 0 ignored)
  - `avian-avbd-cloth`: 18 passed (10 `avbd_ogc_jiggle_tests`, 5 `formal_property_tests`, 3 `wet_hosiery_coupling_tests`)
  - `avian-fluid-sim`: 8 passed (2 `character_runoff_tests`, 6 `fluid_mpm_wet_cloth_tests`)
- `python3 scripts/check_wall.py`: PASS (2369 file(s) scanned, 0 violations)
- `Cargo.lock`: internal `bevy-weather-core` dependency lines only; zero external crate churn.
