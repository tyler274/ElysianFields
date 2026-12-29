//! Regression tests for the `avian-fluid-sim` hardening audit.

#![forbid(unsafe_code)]

use avian_fluid_sim::{
    CharacterRunoffConfig, CharacterRunoffState, ClothVertexProxy, FluidBoundaryShape,
    FluidSimError, RigidBodyProxy, WetClothConfig, WetClothCoupler, WetClothEdge,
    WetClothParticles, WetClothState, sample_boundary_particles, step_character_runoff,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn sample_boundary_particles_caps_extreme_shapes_and_sanitizes_non_finite() {
    let huge_box = RigidBodyProxy {
        id: 1,
        shape: FluidBoundaryShape::Box {
            half_extents: [10_000.0, 10_000.0, f32::INFINITY],
        },
        position: [0.0, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        linear_velocity: [0.0, 0.0, 0.0],
        angular_velocity: [0.0, 0.0, 0.0],
        mass: 1.0,
        is_dynamic: false,
    };
    let box_samples = sample_boundary_particles(&huge_box, f32::NAN, 0.1);
    assert!(!box_samples.is_empty());
    assert!(box_samples.len() <= 8_000);
    for s in &box_samples {
        assert!(s.position.iter().all(|v| v.is_finite()));
        assert!(s.normal.iter().all(|v| v.is_finite()));
    }

    let huge_capsule = RigidBodyProxy {
        id: 2,
        shape: FluidBoundaryShape::Capsule {
            half_height: 50_000.0,
            radius: f32::NAN,
        },
        ..huge_box
    };
    let cap_samples = sample_boundary_particles(&huge_capsule, 0.01, 0.05);
    assert!(!cap_samples.is_empty());
    assert!(cap_samples.len() <= 4_096);
    for s in &cap_samples {
        assert!(s.position.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn wet_cloth_rejects_out_of_bounds_edges_and_sanitizes_nan_export() {
    let cfg = WetClothConfig::default();
    let mut coupler = WetClothCoupler::new(cfg, 64).expect("valid wet cloth coupler");
    let vertices = vec![
        ClothVertexProxy {
            position: [0.0, 0.0, 0.0],
            velocity: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            dry_mass: 0.1,
        },
        ClothVertexProxy {
            position: [0.02, 0.0, 0.0],
            velocity: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            dry_mass: 0.1,
        },
    ];
    let mut state = WetClothState::with_vertex_count(vertices.len());
    state.wetness[0] = f32::NAN;
    let oob_edges = [WetClothEdge { a: 0, b: 99 }];
    let mut p_vel = Vec::new();
    let err = coupler
        .couple_step(
            0.016,
            [0.0, -9.81, 0.0],
            WetClothParticles {
                positions: &[],
                velocities: &mut p_vel,
                masses: &[],
                is_snow: false,
            },
            &vertices,
            &oob_edges,
            &mut state,
        )
        .expect_err("oob edge must fail closed");
    assert!(matches!(err, FluidSimError::InvalidEdgeIndex { .. }));

    let exported = coupler.export_buffer(&state);
    assert!(
        exported
            .wetness
            .iter()
            .all(|w| w.is_finite() && *w >= 0.0 && *w <= 1.0)
    );
}

#[test]
fn character_runoff_self_heals_nan_total_shed_mass() {
    let mut state = CharacterRunoffState::dry();
    state.total_shed_mass_kg = f32::NAN;
    let mut wetness = CharacterWetnessState::dry();
    wetness.upper_chest_wetness = 1.0;
    wetness.shoulder_wetness = 1.0;
    wetness.cleavage_channel_flux = 1.0;
    wetness.clavicle_pool = 1.0;
    wetness.bodice_wicking_level = 1.0;
    wetness.skirt_hem_wetness = 1.0;
    wetness.ground_puddle_wetness = 1.0;
    let droplets = step_character_runoff(
        &mut state,
        &wetness,
        [25.0, 0.0, 0.0],
        0.05,
        &CharacterRunoffConfig::default(),
    );
    assert!(!droplets.is_empty());
    assert!(state.is_finite_and_non_negative());
}
