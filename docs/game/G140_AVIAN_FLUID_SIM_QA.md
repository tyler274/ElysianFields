# G140 Avian Fluid Sim QA

Scope: `crates/avian-fluid-sim` integration test `tests/g140_avian_fluid_sim_qa_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **DFSPH Config Validation, CFL/dt Clamping & Stability**:
   - `DfsphConfig::validate` rejects zero, negative, `NaN`, `+Inf`, and `-Inf` scalars across positive and non-negative parameter groups as well as non-power-of-two `hash_table_size` values.
   - `DfsphSolver::step` safely no-ops on empty pools and invalid `dt` (`0.0`, negative, `NaN`, `+-Inf`) without mutating particle positions.
   - Extreme finite `dt` (`10.0`) clamps to `max_dt`, keeping all particle positions finite within domain bounds and velocities finite within `max_speed`.
   - `cubic_spline_w` and `cubic_spline_grad` vanish cleanly at and beyond smoothing radius `h`.
2. **Particle Pool & Pure-Integer Wetness Conservation**:
   - `FluidParticlePoolState` rejects `0` and `MAX_FLUID_PARTICLE_POOL_CAP + 1`, preserves `active + total_retired == total_spawned` under `u32::MAX` spawns/retires, and flags tampered `active_count > max_cap`.
   - `step_wetness_rain_and_evap_pure` preserves `retained + runoff == clamped_rain_input` and `next_wetness <= FLUID_BPS_SCALE` under `u16::MAX` inputs.
3. **Runoff & Spatial Hash NaN/Inf Guards**:
   - `SpatialHashConfig::validate` rejects `NaN` `cell_size` and non-power-of-two `table_size`.
   - `step_character_runoff` rejects `0.0`/negative/`NaN`/`+-Inf` `dt` as strict no-ops (matching `DfsphSolver::step`) and clamps `NaN`/`+-Inf`/extreme accelerations while keeping film masses and emitted droplet payloads finite and positive.

## Findings (Resolved)

- **`step_character_runoff` `+Inf` `dt` asymmetry (fixed)**: Replaced `clamp_finite(dt_s, 0.0, 0.25)` with an early `if !dt_s.is_finite() || dt_s <= 0.0 { return Vec::new(); }` guard and `dt_s.min(0.25)`, matching `DfsphSolver::step` and leaving `state` untouched on invalid `dt_s`.
