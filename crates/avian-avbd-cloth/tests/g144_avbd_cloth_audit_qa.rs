//! G144 QA audit suite for `avian-avbd-cloth`:
//! non-finite AVBD external forces/mass/gravity guards, OGC segment/triangle
//! and obstacle query safety, soft-tissue cage/energy sanitization, and
//! deterministic multi-step repeatability.

#![forbid(unsafe_code)]

use avian_avbd_cloth::ogc::{closest_point_on_segment, closest_point_on_triangle};
use avian_avbd_cloth::{
    AvbdParams, AvbdSolver, ClothPanelSpec, DistanceConstraint, OgcConfig, OgcObstacle, OgcSolver,
    SoftTissueCage, SoftTissueJiggleChain, SoftTissueNode, VolumeTetrahedron,
};
use bevy::math::Vec3;

#[test]
fn avbd_sanitizes_non_finite_forces_mass_gravity_and_stays_deterministic() {
    let spec = ClothPanelSpec {
        cols: 3,
        rows: 3,
        spacing: 0.1,
        origin: Vec3::new(0.0, 1.0, 0.0),
        vertex_mass: 0.05,
        stretch_stiffness: 1.0e4,
        bend_stiffness: 20.0,
    };
    let mut a = AvbdSolver::grid_panel(spec, AvbdParams::default())
        .expect("grid panel a")
        .0;
    let mut b = a.clone();

    // Inject non-finite gravity, external force, and mass on one solver.
    let mut poisoned = a.clone();
    poisoned.params.gravity = Vec3::new(f32::NAN, f32::NEG_INFINITY, 0.0);
    poisoned.external_forces[4] = Vec3::new(f32::INFINITY, f32::NAN, 0.0);
    poisoned.masses[5] = f32::INFINITY;
    let obs = [OgcObstacle::Sphere {
        id: 1,
        center: Vec3::new(0.1, 0.85, 0.0),
        radius: 0.05,
        offset: 0.002,
        layer: 0,
        friction: f32::NAN,
    }];
    let cfg = OgcConfig {
        barrier_weight: f32::INFINITY,
        ..OgcConfig::default()
    };
    let p_stats = poisoned.step(1.0 / 120.0, &obs, Some(&cfg));
    assert!(p_stats.all_finite);
    assert!(poisoned.positions.iter().all(|p| p.is_finite()));
    assert!(poisoned.velocities.iter().all(|v| v.is_finite()));
    assert!(
        poisoned
            .distance_constraints
            .iter()
            .all(|c| c.lambda.is_finite() && c.penalty.is_finite())
    );

    // Deterministic repeatability across identical solvers.
    for _ in 0..10 {
        let sa = a.step(1.0 / 120.0, &obs, Some(&OgcConfig::default()));
        let sb = b.step(1.0 / 120.0, &obs, Some(&OgcConfig::default()));
        assert!(sa.all_finite && sb.all_finite);
    }
    assert_eq!(a.positions, b.positions);
    assert_eq!(a.velocities, b.velocities);

    // Invalid vertex index must fail closed on topology rebuild.
    let mut bad_topo = a.clone();
    bad_topo.push_distance_constraint(DistanceConstraint::cloth_stretch(0, 999, 0.1, 100.0));
    assert!(bad_topo.rebuild_topology().is_err());
}

#[test]
fn ogc_closest_point_queries_and_clamp_reject_non_finite_inputs() {
    let seg_nan = closest_point_on_segment(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(1.0, 0.0, 0.0),
    );
    assert!(seg_nan.is_finite());

    let seg_inf = closest_point_on_segment(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(f32::MAX, f32::MAX, 0.0),
    );
    assert!(seg_inf.is_finite());

    let tri_nan = closest_point_on_triangle(
        Vec3::new(0.0, f32::INFINITY, 0.0),
        Vec3::ZERO,
        Vec3::X,
        Vec3::Y,
    );
    assert!(tri_nan.is_finite());

    let bad_sphere = OgcObstacle::Sphere {
        id: 7,
        center: Vec3::ZERO,
        radius: f32::INFINITY,
        offset: f32::NAN,
        layer: 0,
        friction: f32::INFINITY,
    };
    assert!(
        bad_sphere
            .query_point(Vec3::new(f32::NAN, 0.0, 0.0), 0.01)
            .is_none()
    );
    let contact = bad_sphere
        .query_point(Vec3::new(0.0, 1.0, 0.0), f32::INFINITY)
        .expect("finite query point returns finite contact");
    assert!(contact.signed_distance.is_finite());
    assert!(contact.contact_point.is_finite());
    assert!((0.0..=1.0).contains(&contact.friction));

    let mut pos = [Vec3::new(f32::NAN, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)];
    let prev = [Vec3::new(0.0, 1.0, 0.0), Vec3::ZERO];
    OgcSolver::clamp_displacements(&mut pos, &prev, &[0.5, 0.5]);
    assert_eq!(pos[0], prev[0]);
    assert!((pos[1].length() - 0.5).abs() <= 1.0e-5);
}

#[test]
fn soft_tissue_cage_and_energy_sanitize_non_finite_state() {
    let bad_node = SoftTissueNode::new(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::ZERO, f32::INFINITY);
    assert!(bad_node.position.is_finite());
    assert!(bad_node.mass.is_finite() && bad_node.mass > 0.0);
    assert!(bad_node.inertia.is_finite() && bad_node.inertia > 0.0);

    let mut chain = SoftTissueJiggleChain::linear_chain(
        "cage_qa",
        Vec3::ZERO,
        Vec3::new(0.0, -0.1, 0.0),
        4,
        0.02,
    );
    chain.cage = Some(SoftTissueCage {
        tetrahedra: vec![VolumeTetrahedron {
            indices: [0, 1, 2, 3],
            rest_volume: f32::NAN,
        }],
        stiffness: 1.0,
    });
    let before: Vec<Vec3> = chain.nodes.iter().map(|n| n.position).collect();
    if let Some(cage) = &chain.cage {
        cage.preserve_volume(&mut chain.nodes);
    }
    let after: Vec<Vec3> = chain.nodes.iter().map(|n| n.position).collect();
    assert_eq!(before, after);

    chain.linear_stiffness = f32::NAN;
    chain.angular_stiffness = f32::NEG_INFINITY;
    chain.nodes[0].mass = f32::INFINITY;
    let energy = chain.total_mechanical_energy();
    assert!(energy.is_finite() && energy >= 0.0);
}
