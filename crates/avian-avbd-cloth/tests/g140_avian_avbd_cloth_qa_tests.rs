#![forbid(unsafe_code)]
//! G140 QA integration tests for `avian-avbd-cloth`: AVBD/jiggle stability,
//! constraint bounds, and NaN/Inf fail-closed rejection.

use avian_avbd_cloth::{
    AvbdError, AvbdParams, AvbdSolver, ClothPanelSpec, DEFAULT_FIXED_DT, DistanceConstraint,
    OgcObstacle, PinConstraint, SoftTissueJiggleChain, SpringJoint6DofDescriptor,
    WET_HOSIERY_KANI_HARNESS_COUNT, compute_garter_tension_n, compute_skindentation_depth_m,
    compute_wet_effective_mass_kg, compute_wet_jiggle_damping,
};
use bevy::math::Vec3;

fn sample_panel_spec() -> ClothPanelSpec {
    ClothPanelSpec {
        cols: 3,
        rows: 3,
        spacing: 0.08,
        origin: Vec3::new(0.0, 1.0, 0.0),
        vertex_mass: 0.02,
        stretch_stiffness: 1_500.0,
        bend_stiffness: 12.0,
    }
}

fn sample_joint() -> SpringJoint6DofDescriptor {
    SpringJoint6DofDescriptor {
        name: "qa_joint".to_owned(),
        parent_bone_index: 0,
        child_bone_index: 1,
        position: [0.0, 0.1, 0.0],
        rotation_euler_xyz: [0.0, 0.0, 0.0],
        linear_limit_min: [-0.05, -0.05, -0.05],
        linear_limit_max: [0.05, 0.05, 0.05],
        angular_limit_min: [-0.4, -0.4, -0.4],
        angular_limit_max: [0.4, 0.4, 0.4],
        linear_spring_stiffness: [80.0, 80.0, 80.0],
        angular_spring_stiffness: [40.0, 40.0, 40.0],
        linear_damping: 1.5,
        angular_damping: 0.8,
        mass: 0.25,
        gravity_scale: 1.0,
    }
}

#[test]
fn avbd_solver_validates_panel_constraints_and_rejects_bad_dt() {
    let params = AvbdParams::default();

    // Invalid grid dimensions, spacing, and vertex mass fail closed.
    for (cols, rows, spacing, mass) in [
        (1, 3, 0.08, 0.02),
        (3, 1, 0.08, 0.02),
        (3, 3, 0.0, 0.02),
        (3, 3, -0.05, 0.02),
        (3, 3, f32::NAN, 0.02),
        (3, 3, f32::INFINITY, 0.02),
        (3, 3, 0.08, -0.1),
        (3, 3, 0.08, f32::NAN),
        (3, 3, 0.08, f32::NEG_INFINITY),
    ] {
        let spec = ClothPanelSpec {
            cols,
            rows,
            spacing,
            vertex_mass: mass,
            ..sample_panel_spec()
        };
        assert!(
            matches!(
                AvbdSolver::grid_panel(spec, params),
                Err(AvbdError::InvalidParameter { .. })
            ),
            "expected InvalidParameter for cols={cols} rows={rows} spacing={spacing} mass={mass}"
        );
    }

    // Zero vertex mass is accepted (non-negative static vertices) and steps finitely.
    let (mut zero_mass_solver, _) = AvbdSolver::grid_panel(
        ClothPanelSpec {
            vertex_mass: 0.0,
            ..sample_panel_spec()
        },
        params,
    )
    .expect("zero vertex mass allowed");
    zero_mass_solver.rebuild_topology().expect("topology");
    let zero_stats = zero_mass_solver.step(DEFAULT_FIXED_DT, &[], None);
    assert!(zero_stats.all_finite);

    // Out-of-bounds distance constraint fails rebuild_topology cleanly.
    let (mut bad_solver, _) =
        AvbdSolver::grid_panel(sample_panel_spec(), params).expect("valid panel");
    let count = bad_solver.positions.len();
    bad_solver.push_distance_constraint(DistanceConstraint::cloth_stretch(0, count, 0.1, 100.0));
    assert!(matches!(
        bad_solver.rebuild_topology(),
        Err(AvbdError::VertexIndexOutOfBounds {
            index,
            vertex_count,
        }) if index == count && vertex_count == count
    ));

    // Zero, negative, NaN, and Inf dt leave vertex positions untouched and finite.
    let (mut solver, _) = AvbdSolver::grid_panel(sample_panel_spec(), params).expect("valid panel");
    solver.push_pin_constraint(PinConstraint::hard_pin(0, Vec3::new(0.0, 1.0, 0.0)));
    solver.push_pin_constraint(PinConstraint::hard_pin(2, Vec3::new(0.16, 1.0, 0.0)));
    solver.rebuild_topology().expect("valid topology");

    let initial_pos = solver.positions.clone();
    for bad_dt in [0.0, -0.008, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let stats = solver.step(bad_dt, &[], None);
        assert!(stats.all_finite);
        assert_eq!(solver.positions, initial_pos);
    }

    // Pinned cloth remains finite and respects hard pins under 60 fixed steps.
    let plane = OgcObstacle::Plane {
        id: 1,
        point: Vec3::new(0.0, 0.5, 0.0),
        normal: Vec3::ZERO, // Degenerate normal falls back cleanly to +Y.
        offset: -0.01,      // Negative offset clamps to 0.0.
        layer: 0,
        friction: 9.0, // Excess friction clamps to 1.0.
    };
    for _ in 0..60 {
        let stats = solver.step(DEFAULT_FIXED_DT, std::slice::from_ref(&plane), None);
        assert!(stats.all_finite);
    }
    assert!(solver.positions.iter().all(|p| p.is_finite()));
    assert!((solver.positions[0] - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5);
    assert!((solver.positions[2] - Vec3::new(0.16, 1.0, 0.0)).length() < 1e-5);
    assert!(
        solver
            .coloring
            .is_valid(&solver.distance_constraints, &solver.dihedral_constraints)
    );
}

#[test]
fn jiggle_chain_and_joint_descriptor_reject_non_finite_and_decay_energy() {
    let base = sample_joint();
    assert!(base.validate().is_ok());

    let mut bad_mass = base.clone();
    bad_mass.mass = f32::NAN;
    assert!(bad_mass.validate().is_err());

    let mut zero_mass = base.clone();
    zero_mass.mass = 0.0;
    assert!(zero_mass.validate().is_err());

    let mut bad_damp = base.clone();
    bad_damp.linear_damping = f32::NEG_INFINITY;
    assert!(bad_damp.validate().is_err());

    let mut bad_ang_damp = base.clone();
    bad_ang_damp.angular_damping = -0.01;
    assert!(bad_ang_damp.validate().is_err());

    let mut inverted_lin = base.clone();
    inverted_lin.linear_limit_min[1] = 0.2;
    inverted_lin.linear_limit_max[1] = 0.1;
    assert!(inverted_lin.validate().is_err());

    let mut inverted_ang = base.clone();
    inverted_ang.angular_limit_min[2] = 0.5;
    inverted_ang.angular_limit_max[2] = -0.5;
    assert!(inverted_ang.validate().is_err());

    let mut bad_stiff = base.clone();
    bad_stiff.linear_spring_stiffness[0] = f32::INFINITY;
    assert!(bad_stiff.validate().is_err());

    let mut bad_ang_stiff = base;
    bad_ang_stiff.angular_spring_stiffness[1] = -1.0;
    assert!(bad_ang_stiff.validate().is_err());

    // Jiggle chain rejects non-finite / OOB impulses and resets on bad dt.
    let mut chain = SoftTissueJiggleChain::linear_chain(
        "qa_chain",
        Vec3::ZERO,
        Vec3::new(0.0, -0.06, 0.0),
        3,
        0.1,
    );
    chain.apply_velocity_impulse(99, Vec3::Y);
    chain.apply_velocity_impulse(0, Vec3::new(f32::NAN, 0.0, 0.0));
    chain.apply_velocity_impulse(1, Vec3::new(0.0, f32::INFINITY, 0.0));
    assert_eq!(chain.total_mechanical_energy(), 0.0);

    // Finite impulse must monotonically decay energy under fixed 120 Hz steps.
    chain.apply_velocity_impulse(2, Vec3::new(0.8, 0.0, 0.2));
    let initial_energy = chain.total_mechanical_energy();
    assert!(initial_energy.is_finite() && initial_energy > 0.0);
    let mut prev_energy = initial_energy;
    for _ in 0..24 {
        chain.step_fixed(DEFAULT_FIXED_DT);
        let energy = chain.total_mechanical_energy();
        assert!(energy.is_finite());
        assert!(
            energy <= prev_energy + 1e-4,
            "energy grew: {prev_energy} -> {energy}"
        );
        prev_energy = energy;
    }
    assert!(prev_energy < initial_energy);

    // Non-finite, negative, and hitch-gap dt trigger safety reset to rest.
    for bad_dt in [-0.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25] {
        chain.apply_velocity_impulse(0, Vec3::new(0.5, 0.0, 0.0));
        let prev_resets = chain.reset_count;
        assert!(chain.step(bad_dt), "expected safety reset for dt={bad_dt}");
        assert_eq!(chain.reset_count, prev_resets + 1);
        assert_eq!(chain.total_mechanical_energy(), 0.0);
    }
}

#[test]
fn wet_hosiery_coupling_and_ogc_queries_stay_finite_and_bounded() {
    assert_eq!(WET_HOSIERY_KANI_HARNESS_COUNT, 3);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -10.0, f32::MAX] {
        let mass = compute_wet_effective_mass_kg(bad, bad, bad);
        assert!(mass.is_finite() && (0.001..=300.0).contains(&mass));

        let damp = compute_wet_jiggle_damping(bad, bad, bad);
        assert!(damp.is_finite() && (0.05..=8.0).contains(&damp));

        let tension = compute_garter_tension_n(bad, bad, bad, bad);
        assert!(tension.is_finite() && (0.0..=50.0).contains(&tension));

        let depth = compute_skindentation_depth_m(bad, bad, bad, bad, bad);
        assert!(depth.is_finite() && (0.0..=0.02).contains(&depth));
    }

    // Centerline sphere/capsule queries yield finite unit normals with clamped friction.
    let sphere = OgcObstacle::Sphere {
        id: 7,
        center: Vec3::ZERO,
        radius: 0.1,
        offset: 0.02,
        layer: 1,
        friction: -0.5,
    };
    let contact = sphere
        .query_point(Vec3::ZERO, -1.0)
        .expect("sphere contact");
    assert!(contact.normal.is_finite());
    assert!((contact.normal.length() - 1.0).abs() < 1e-5);
    assert_eq!(contact.friction, 0.0);
    assert!((contact.signed_distance - (-0.12)).abs() < 1e-5);
}
