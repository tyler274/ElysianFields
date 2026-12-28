# Avian Fluid Sim: Particle Pool & Wetness Bounds

Pure-integer fixed-point bounds for SPH/XPBD fluid particle pools, material
wetness/porosity clamping, monotonic evaporation decay, and exact rain runoff
conservation in `crates/avian-fluid-sim/src/fluid_particle_and_wetness_bounds.rs`.

## Components

- **Bounded fluid particle pool (`spawn_particles_bounded_pure`, `retire_particles_bounded_pure`, `FluidParticlePoolState`)**:
  Enforces `1..=MAX_FLUID_PARTICLE_POOL_CAP` (`262_144`, default `65_536`),
  guarantees `active <= cap`, `granted + rejected == requested`, and
  `active + total_retired == total_spawned` without overflow or underflow.
- **Wetness & porosity clamping (`clamp_wetness_bps_pure`, `clamp_porosity_bps_pure`)**:
  Bounds surface wetness and material porosity strictly inside `0..=10_000` bps.
- **Rain runoff conservation & evaporation (`split_rain_absorption_and_runoff_pure`, `step_evaporation_decay_pure`, `step_wetness_rain_and_evap_pure`)**:
  Guarantees `retained_bps + runoff_bps == clamped_rain_input_bps`,
  `wet_after_rain <= 10_000`, and monotonic non-increasing evaporation decay.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_fluid_pool_spawn_retire_conserved`
- `proof_wetness_runoff_and_evaporation_invariants`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p avian-fluid-sim -- --check`
- `cargo clippy -p avian-fluid-sim --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p avian-fluid-sim --offline --locked -j 2`
- `cargo test -p avian-fluid-sim --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
