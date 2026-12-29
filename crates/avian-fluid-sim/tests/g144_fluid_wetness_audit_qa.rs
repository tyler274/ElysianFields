//! G144.49 QA audit suite for `avian-fluid-sim`:
//! - Pure-integer fluid particle pool caps and exact spawn/retire conservation
//! - Rain absorption/runoff conservation and monotonic evaporation decay
//! - Character runoff sanitizes non-finite accelerations and delta times

#![forbid(unsafe_code)]

use avian_fluid_sim::{
    CharacterRunoffConfig, CharacterRunoffState, FLUID_BPS_SCALE, FluidParticlePoolState,
    FluidPoolBoundsError, MAX_FLUID_PARTICLE_POOL_CAP, step_character_runoff,
    step_wetness_rain_and_evap_pure,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn fluid_particle_pool_and_wetness_runoff_conserve_bounds() {
    assert!(matches!(
        FluidParticlePoolState::new(0),
        Err(FluidPoolBoundsError::ZeroPoolCap)
    ));
    assert!(matches!(
        FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP + 1),
        Err(FluidPoolBoundsError::PoolCapTooLarge { .. })
    ));

    let mut pool = FluidParticlePoolState::new(100).expect("valid pool");
    assert_eq!(pool.spawn(80), (80, 0));
    assert_eq!(pool.spawn(50), (20, 30));
    assert_eq!(pool.retire(40), 40);
    assert_eq!(pool.retire(999), 60);
    assert_eq!(pool.active_count, 0);
    assert!(pool.invariants_hold());

    let out = step_wetness_rain_and_evap_pure(9_000, 10_000, 12_000, 500);
    assert!(out.conservation_verified);
    assert_eq!(out.clamped_rain_input_bps, FLUID_BPS_SCALE);
    assert_eq!(
        out.retained_bps + out.runoff_bps,
        out.clamped_rain_input_bps
    );
    assert!(out.next_wetness_bps <= FLUID_BPS_SCALE);
}

#[test]
fn character_runoff_sanitizes_non_finite_inputs() {
    let mut state = CharacterRunoffState::dry();
    let cfg = CharacterRunoffConfig::default();
    let wet = CharacterWetnessState {
        upper_chest_wetness: f32::NAN,
        shoulder_wetness: 0.9,
        cleavage_channel_flux: 0.8,
        clavicle_pool: f32::INFINITY,
        bodice_wicking_level: 0.7,
        skirt_hem_wetness: 0.6,
        ground_puddle_wetness: 0.5,
        ..CharacterWetnessState::default()
    };

    let empty = step_character_runoff(&mut state, &wet, [f32::NAN, 0.0, 0.0], f32::NAN, &cfg);
    assert!(empty.is_empty());
    assert!(state.is_finite_and_non_negative());

    let droplets = step_character_runoff(
        &mut state,
        &wet,
        [f32::INFINITY, f32::NEG_INFINITY, 10.0],
        0.05,
        &cfg,
    );
    assert!(state.is_finite_and_non_negative());
    assert!(state.total_liquid_mass_kg().is_finite());
    for drop in droplets {
        assert!(drop.mass_kg.is_finite() && drop.mass_kg > 0.0);
        assert!(drop.velocity.iter().all(|v| v.is_finite()));
    }
}
