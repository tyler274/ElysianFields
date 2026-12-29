//! Integration tests for bounded SPH/XPBD fluid particle pool caps, wetness/porosity
//! clamping, monotonic evaporation decay, and rain runoff conservation.

use avian_fluid_sim::{
    DEFAULT_FLUID_PARTICLE_CAP, FLUID_BPS_SCALE, FluidParticlePoolState, FluidPoolBoundsError,
    MAX_FLUID_PARTICLE_POOL_CAP, clamp_porosity_bps_pure, clamp_wetness_bps_pure,
    retire_particles_bounded_pure, spawn_particles_bounded_pure,
    split_rain_absorption_and_runoff_pure, step_evaporation_decay_pure,
    step_wetness_rain_and_evap_pure,
};

#[test]
fn fluid_particle_pool_enforces_cap_and_exact_conservation() {
    assert_eq!(
        FluidParticlePoolState::new(0),
        Err(FluidPoolBoundsError::ZeroPoolCap)
    );
    assert_eq!(
        FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP + 1),
        Err(FluidPoolBoundsError::PoolCapTooLarge {
            cap: MAX_FLUID_PARTICLE_POOL_CAP + 1,
            max: MAX_FLUID_PARTICLE_POOL_CAP,
        })
    );

    let mut pool = FluidParticlePoolState::new(100).expect("valid pool");
    assert_eq!(pool.spawn(60), (60, 0));
    assert_eq!(pool.spawn(55), (40, 15));
    assert_eq!(pool.active_count, 100);
    assert_eq!(pool.total_rejected, 15);
    assert!(pool.invariants_hold());

    assert_eq!(pool.retire(120), 100);
    assert_eq!(pool.active_count, 0);
    assert_eq!(pool.total_retired, 100);
    assert!(pool.invariants_hold());

    assert_eq!(
        spawn_particles_bounded_pure(
            DEFAULT_FLUID_PARTICLE_CAP - 10,
            25,
            DEFAULT_FLUID_PARTICLE_CAP
        ),
        (DEFAULT_FLUID_PARTICLE_CAP, 10, 15)
    );
    assert_eq!(retire_particles_bounded_pure(5, 9), (0, 5));
}

#[test]
fn wetness_porosity_evaporation_and_runoff_conserve_exact_totals() {
    assert_eq!(clamp_wetness_bps_pure(15_000), FLUID_BPS_SCALE);
    assert_eq!(clamp_porosity_bps_pure(12_345), FLUID_BPS_SCALE);

    // Non-porous surface sheds 100% of rain as runoff.
    assert_eq!(
        split_rain_absorption_and_runoff_pure(2_000, 0, 4_000),
        (0, 4_000)
    );

    // Partially porous dry surface absorbs 50% and runs off 50%.
    assert_eq!(
        split_rain_absorption_and_runoff_pure(0, 5_000, 4_000),
        (2_000, 2_000)
    );

    // Near-saturated surface caps absorption at remaining dry capacity (500 bps).
    assert_eq!(
        split_rain_absorption_and_runoff_pure(9_500, 10_000, 2_000),
        (500, 1_500)
    );

    // Evaporation decay is strictly monotonic and clamped to zero floor.
    assert_eq!(step_evaporation_decay_pure(12_000, 1_500), 8_500);
    assert_eq!(step_evaporation_decay_pure(400, 900), 0);

    let step = step_wetness_rain_and_evap_pure(8_000, 6_000, 5_000, 1_000);
    assert!(step.conservation_verified);
    assert_eq!(step.retained_bps, 2_000);
    assert_eq!(step.runoff_bps, 3_000);
    assert_eq!(step.evaporated_bps, 1_000);
    assert_eq!(step.next_wetness_bps, 9_000);
}
