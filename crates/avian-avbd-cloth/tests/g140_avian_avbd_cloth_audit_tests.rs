#![forbid(unsafe_code)]

use avian_avbd_cloth::{
    AvbdError, AvbdParams, AvbdSolver, ClothPanelSpec, DistanceConstraint, GarterStrapRig,
    MAX_AVBD_ITERATIONS, MAX_CLOTH_GRID_VERTICES, MAX_OGC_PROJECTION_ITERATIONS, MAX_STRAP_SAMPLES,
    OgcConfig, OgcObstacle, OgcSolver, SoftTissueCage, SoftTissueJiggleChain, ThighCapsuleProxy,
    VolumeTetrahedron,
};
use bevy::math::Vec3;

#[test]
fn avbd_grid_panel_caps_vertex_count_and_rejects_non_finite_stiffness() {
    let params = AvbdParams::default();
    let oversized = ClothPanelSpec {
        cols: 300,
        rows: 300,
        spacing: 0.05,
        origin: Vec3::ZERO,
        vertex_mass: 0.01,
        stretch_stiffness: 1.0e3,
        bend_stiffness: 10.0,
    };
    assert!(oversized.cols * oversized.rows > MAX_CLOTH_GRID_VERTICES);
    assert!(matches!(
        AvbdSolver::grid_panel(oversized, params),
        Err(AvbdError::InvalidParameter {
            name: "cols/rows",
            ..
        })
    ));

    let nan_stretch = ClothPanelSpec {
        cols: 4,
        rows: 4,
        stretch_stiffness: f32::NAN,
        ..oversized
    };
    assert!(matches!(
        AvbdSolver::grid_panel(nan_stretch, params),
        Err(AvbdError::InvalidParameter {
            name: "stretch_stiffness",
            ..
        })
    ));

    let inf_bend = ClothPanelSpec {
        cols: 4,
        rows: 4,
        bend_stiffness: f32::INFINITY,
        ..oversized
    };
    assert!(matches!(
        AvbdSolver::grid_panel(inf_bend, params),
        Err(AvbdError::InvalidParameter {
            name: "bend_stiffness",
            ..
        })
    ));

    let bad_c = DistanceConstraint::cloth_stretch(0, 1, f32::INFINITY, f32::NAN);
    assert_eq!(bad_c.rest_length, 0.0);
    assert_eq!(bad_c.stiffness, 0.0);
    assert!(bad_c.penalty.is_finite());
}

#[test]
fn avbd_step_sanitizes_nan_params_and_caps_iterations() {
    let params = AvbdParams {
        iterations: u32::MAX,
        warm_start_gamma: f32::NAN,
        penalty_ramp_beta: f32::INFINITY,
        min_penalty: f32::NAN,
        velocity_damping: f32::NAN,
        gravity: Vec3::new(0.0, -9.81, 0.0),
        contact_stiffness: f32::INFINITY,
        max_newton_step: f32::NAN,
    };
    let spec = ClothPanelSpec {
        cols: 2,
        rows: 2,
        spacing: 0.1,
        origin: Vec3::ZERO,
        vertex_mass: 0.02,
        stretch_stiffness: 1.0e3,
        bend_stiffness: 1.0,
    };
    let (mut solver, _tris) = AvbdSolver::grid_panel(spec, params).expect("valid 2x2 panel");
    let stats = solver.step(1.0e-30, &[], None);
    assert_eq!(stats.iterations, MAX_AVBD_ITERATIONS);
    assert!(stats.all_finite);
    assert!(solver.positions.iter().all(|p| p.is_finite()));
    assert!(solver.velocities.iter().all(|v| v.is_finite()));
    assert!(
        solver
            .distance_constraints
            .iter()
            .all(|c| c.lambda.is_finite() && c.penalty.is_finite())
    );
}

#[test]
fn jiggle_ogc_and_strap_guard_nan_and_iteration_caps() {
    let mut chain =
        SoftTissueJiggleChain::linear_chain("audit", Vec3::ZERO, Vec3::NEG_Y * 0.1, 4, 0.05);
    chain.max_timestamp_gap_secs = f32::INFINITY;
    chain.fixed_dt = f32::INFINITY;
    chain.cage = Some(SoftTissueCage {
        tetrahedra: vec![VolumeTetrahedron {
            indices: [0, 1, 2, 3],
            rest_volume: 1.0e-4,
        }],
        stiffness: f32::NAN,
    });
    assert!(chain.step(10.0));
    assert!(
        chain
            .nodes
            .iter()
            .all(|n| n.position.is_finite() && n.velocity.is_finite())
    );

    let ogc = OgcSolver::new(OgcConfig {
        trust_region_fraction: f32::NAN,
        min_trust_region: f32::INFINITY,
        projection_iterations: MAX_OGC_PROJECTION_ITERATIONS.saturating_add(100),
        ..OgcConfig::default()
    });
    let obs = [OgcObstacle::Sphere {
        id: 1,
        center: Vec3::ZERO,
        radius: 0.1,
        offset: 0.01,
        layer: 0,
        friction: f32::NAN,
    }];
    let bounds = ogc.compute_displacement_bounds(&[Vec3::new(0.2, 0.0, 0.0)], &obs);
    assert!(bounds[0].is_finite());
    let mut pos = vec![Vec3::new(0.01, 0.0, 0.0)];
    let prev = pos.clone();
    let mut contacts = Vec::new();
    let stats = ogc.project_penetration_free(&mut pos, &prev, &[false], &obs, &mut contacts);
    assert_eq!(stats.max_penetration_after, 0.0);
    assert!(contacts.iter().all(|c| c.friction.is_finite()));

    let capsule = ThighCapsuleProxy::new(1, Vec3::ZERO, Vec3::NEG_Y * 0.4, 0.08);
    let mut strap = GarterStrapRig::circular_loop("audit-strap", &capsule, 0.5, 0.015, 6.0)
        .expect("valid strap");
    strap.samples = 1_000_000;
    let samples = strap
        .evaluate_centerline(&capsule)
        .expect("bounded centerline");
    assert_eq!(samples.len(), MAX_STRAP_SAMPLES);
}
