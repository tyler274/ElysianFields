#![forbid(unsafe_code)]

use avian_fluid_sim::{
    CharacterRunoffConfig, CharacterRunoffState, DfsphConfig, DfsphSolver, FLUID_BPS_SCALE,
    FluidParticlePoolState, FluidPoolBoundsError, MAX_FLUID_PARTICLE_POOL_CAP,
    clamp_porosity_bps_pure, clamp_wetness_bps_pure, step_character_runoff,
    step_evaporation_decay_pure, step_wetness_rain_and_evap_pure,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn g143_fluid_particle_pool_conservation_and_wetness_bounds() {
    assert_eq!(
        FluidParticlePoolState::new(0),
        Err(FluidPoolBoundsError::ZeroPoolCap)
    );
    assert!(matches!(
        FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP + 1),
        Err(FluidPoolBoundsError::PoolCapTooLarge { .. })
    ));

    let mut pool = FluidParticlePoolState::new(100).expect("valid pool");
    assert_eq!(pool.spawn(70), (70, 0));
    assert_eq!(pool.spawn(50), (30, 20));
    assert!(pool.invariants_hold());
    assert_eq!(pool.retire(40), 40);
    assert_eq!(pool.retire(999), 60);
    assert_eq!(pool.active_count, 0);
    assert!(pool.invariants_hold());

    assert_eq!(clamp_wetness_bps_pure(u16::MAX), FLUID_BPS_SCALE);
    assert_eq!(clamp_porosity_bps_pure(u16::MAX), FLUID_BPS_SCALE);
    assert_eq!(step_evaporation_decay_pure(500, 900), 0);

    let out = step_wetness_rain_and_evap_pure(6_000, 8_000, 7_000, 1_500);
    assert!(out.conservation_verified);
    assert_eq!(
        out.retained_bps + out.runoff_bps,
        out.clamped_rain_input_bps
    );
    assert!(out.next_wetness_bps <= FLUID_BPS_SCALE);
}

#[test]
fn g143_dfsph_config_rejects_non_finite_and_runoff_handles_nan_dt() {
    let bad_cfg = DfsphConfig {
        cfl_factor: f32::NAN,
        ..DfsphConfig::default()
    };
    assert!(DfsphSolver::new(bad_cfg).is_err());

    let bad_speed = DfsphConfig {
        max_speed: f32::INFINITY,
        ..DfsphConfig::default()
    };
    assert!(DfsphSolver::new(bad_speed).is_err());

    let mut runoff_state = CharacterRunoffState::default();
    let wetness = CharacterWetnessState::default();
    let cfg = CharacterRunoffConfig::default();
    let droplets = step_character_runoff(
        &mut runoff_state,
        &wetness,
        [f32::NAN, 0.0, f32::INFINITY],
        f32::NAN,
        &cfg,
    );
    assert!(
        droplets
            .iter()
            .all(|d| d.position.iter().all(|v| v.is_finite()))
    );
    assert!(
        droplets
            .iter()
            .all(|d| d.velocity.iter().all(|v| v.is_finite()))
    );
}
