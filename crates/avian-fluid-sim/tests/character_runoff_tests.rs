#![forbid(unsafe_code)]
//! Integration tests for gravity rivulet runoff and inertial droplet shedding.

use avian_fluid_sim::{
    CharacterRunoffConfig, CharacterRunoffState, RunoffZone, step_character_runoff,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn gravity_rivulets_transport_water_downward_and_shed_under_accel() {
    let cfg = CharacterRunoffConfig::default();
    let mut state = CharacterRunoffState::dry();
    let mut wetness = CharacterWetnessState::dry();
    wetness.shoulder_wetness = 0.85;
    wetness.upper_chest_wetness = 0.90;
    wetness.clavicle_pool = 0.72;
    wetness.cleavage_channel_flux = 0.65;

    // Gentle idle step transports moisture downward with zero shedding.
    let idle_drops = step_character_runoff(&mut state, &wetness, [0.0, 0.0, 0.0], 0.05, &cfg);
    assert!(idle_drops.is_empty());
    assert!(state.zone_mass_kg[RunoffZone::BodiceHem as usize] > 0.0);
    let before_total = state.total_liquid_mass_kg();

    // Rapid sprint/turn acceleration sheds droplets conservatively.
    let shed_drops = step_character_runoff(&mut state, &wetness, [14.0, 3.0, -6.0], 0.05, &cfg);
    assert!(!shed_drops.is_empty());
    assert!(state.total_shed_droplets > 0);
    assert!(state.total_shed_mass_kg > 0.0);
    assert!(state.is_finite_and_non_negative());
    for drop in &shed_drops {
        assert!(drop.mass_kg > 0.0 && drop.mass_kg.is_finite());
        assert!(drop.velocity.iter().all(|v| v.is_finite()));
    }
    // Total mass may only increase from wetness replenishment, never disappear.
    assert!(state.total_liquid_mass_kg() >= before_total - 1.0e-5);
}

#[test]
fn hostile_nan_and_inf_accel_or_dt_never_produce_non_finite_runoff() {
    let cfg = CharacterRunoffConfig::default();
    let mut state = CharacterRunoffState::dry();
    let mut bad = CharacterWetnessState::dry();
    bad.upper_chest_wetness = f32::NAN;
    bad.shoulder_wetness = f32::INFINITY;

    let drops = step_character_runoff(
        &mut state,
        &bad,
        [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
        f32::NAN,
        &cfg,
    );
    assert!(drops.is_empty());
    assert!(state.is_finite_and_non_negative());

    let drops2 = step_character_runoff(&mut state, &bad, [f32::INFINITY, 0.0, 0.0], 0.05, &cfg);
    assert!(state.is_finite_and_non_negative());
    for d in drops2 {
        assert!(d.mass_kg.is_finite() && d.mass_kg >= 0.0);
        assert!(d.velocity.iter().all(|v| v.is_finite()));
    }
}
