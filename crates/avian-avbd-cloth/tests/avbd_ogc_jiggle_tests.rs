//! Integration tests for `avian-avbd-cloth`:
//! - AVBD extreme-stiffness (`1e7`) strap + soft cloth stability & graph coloring
//! - OGC penetration-free tight garment capsule & stacked layer contact
//! - Garter-strap skindentation pressure, trough/bulge volume balance & area stretch
//! - Soft-tissue jiggle energy decay, impulse response, clamps, gap reset & 6-DOF descriptor
//! - Headless Bevy `0.20.1` + `avian3d 0.8.0` plugin integration & GPU dispatch plan

use std::f32::consts::TAU;

use avian_avbd_cloth::{
    AvbdClothMesh, AvbdGpuDispatchPlan, AvbdParams, AvbdSolver, ClothContactField, ClothPanelSpec,
    DEFAULT_FIXED_DT, DihedralBendConstraint, DistanceConstraint, GarterStrapRig, MAX_AREA_STRETCH,
    MIN_AREA_STRETCH, OgcConfig, OgcObstacle, OgcSolver, PinConstraint, SkindentationSurface,
    SoftTissueCage, SoftTissueJiggleChain, SpringJoint6DofDescriptor, ThighCapsuleColliderProxy,
    ThighCapsuleProxy, VolumeTetrahedron, build_headless_avbd_app,
};
use avian3d::prelude::Collider;
use bevy::app::FixedPostUpdate;
use bevy::math::Vec3;
use bevy::transform::components::Transform;

#[test]
fn avbd_stiffness_1e7_strap_coupled_to_soft_cloth_has_no_explosion_or_sag() {
    let params = AvbdParams {
        iterations: 10,
        warm_start_gamma: 0.99,
        penalty_ramp_beta: 2.0e6,
        min_penalty: 10.0,
        velocity_damping: 0.4,
        gravity: Vec3::new(0.0, -9.81, 0.0),
        contact_stiffness: 1.0e5,
        max_newton_step: 0.25,
    };

    // Row 0: inextensible strap (`1e7`), hanging cloth panel below (`1.5e2`).
    let (mut solver, _tris) = AvbdSolver::grid_panel(
        ClothPanelSpec {
            cols: 5,
            rows: 5,
            spacing: 0.05,
            origin: Vec3::ZERO,
            vertex_mass: 0.02,
            stretch_stiffness: 150.0,
            bend_stiffness: 2.0,
        },
        params,
    )
    .expect("grid panel builds");

    // Lock the two top corners as hard pins.
    solver.push_pin_constraint(PinConstraint::hard_pin(0, solver.positions[0]));
    solver.push_pin_constraint(PinConstraint::hard_pin(4, solver.positions[4]));

    // Add inextensible 1e7 strap chain across the top edge (and taut cross-tether).
    for c in 0..4 {
        solver.push_distance_constraint(DistanceConstraint::strap(c, c + 1, 0.05, 1.0e7));
    }
    // Also hang a heavy vertical 1e7 tether from vertex 2 down to vertex 22.
    let tether_rest = 0.20_f32;
    solver.push_distance_constraint(DistanceConstraint::strap(2, 22, tether_rest, 1.0e7));
    solver.masses[22] = 0.25; // heavy buckle load on soft cloth

    solver.rebuild_topology().expect("topology valid");
    assert!(
        solver
            .coloring
            .is_valid(&solver.distance_constraints, &solver.dihedral_constraints),
        "graph coloring must keep all coupled vertices in distinct colors"
    );

    let mut max_strap_rel_err = 0.0_f32;
    let mut final_stats = solver.step(DEFAULT_FIXED_DT, &[], None);
    for _ in 0..239 {
        final_stats = solver.step(DEFAULT_FIXED_DT, &[], None);
        assert!(final_stats.all_finite, "non-finite state detected");
        let strap_len = solver.positions[2].distance(solver.positions[22]);
        let rel_err = (strap_len - tether_rest).abs() / tether_rest;
        max_strap_rel_err = max_strap_rel_err.max(rel_err);
    }

    assert!(
        final_stats.max_active_penalty >= 1.0e5,
        "AVBD penalty ramp should escalate toward 1e7 stiffness, got {}",
        final_stats.max_active_penalty
    );
    assert!(
        max_strap_rel_err < 0.015,
        "1e7 strap stretched too far under heavy load: max_rel_err={max_strap_rel_err}"
    );
    assert!(
        final_stats.max_pin_error < 1e-6,
        "hard pins must stay locked: err={}",
        final_stats.max_pin_error
    );
}

#[test]
fn avbd_graph_coloring_is_deterministic_and_repeatable() {
    let make_solver = || {
        let (mut s, _) = AvbdSolver::grid_panel(
            ClothPanelSpec {
                cols: 4,
                rows: 4,
                spacing: 0.06,
                origin: Vec3::ZERO,
                vertex_mass: 0.015,
                stretch_stiffness: 250.0,
                bend_stiffness: 5.0,
            },
            AvbdParams::default(),
        )
        .expect("grid panel");
        s.push_pin_constraint(PinConstraint::hard_pin(0, s.positions[0]));
        s.push_pin_constraint(PinConstraint::hard_pin(3, s.positions[3]));
        s.rebuild_topology().expect("rebuild");
        s
    };

    let mut a = make_solver();
    let mut b = make_solver();
    assert_eq!(a.coloring, b.coloring);

    for _ in 0..40 {
        a.step(DEFAULT_FIXED_DT, &[], None);
        b.step(DEFAULT_FIXED_DT, &[], None);
    }
    assert_eq!(a.positions, b.positions);
    assert_eq!(a.velocities, b.velocities);
}

#[test]
fn avbd_dihedral_bend_constraint_resists_folding_cleanly() {
    let positions = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 0.1),
        Vec3::new(0.1, 0.05, 0.05),
        Vec3::new(-0.1, 0.05, 0.05),
    ];
    let mut solver = AvbdSolver::new(
        positions,
        0.01,
        AvbdParams {
            gravity: Vec3::ZERO,
            iterations: 10,
            ..AvbdParams::default()
        },
    )
    .expect("solver");
    solver.push_pin_constraint(PinConstraint::hard_pin(0, solver.positions[0]));
    solver.push_pin_constraint(PinConstraint::hard_pin(1, solver.positions[1]));
    solver.push_dihedral_constraint(DihedralBendConstraint::new(0, 1, 2, 3, 0.0, 20.0));
    solver.rebuild_topology().expect("topology");

    let initial = solver.step(DEFAULT_FIXED_DT, &[], None);
    let mut latest = initial;
    for _ in 0..60 {
        latest = solver.step(DEFAULT_FIXED_DT, &[], None);
        assert!(latest.all_finite);
    }
    assert!(
        latest.max_bend_error < initial.max_bend_error,
        "bend error should decrease: initial={} final={}",
        initial.max_bend_error,
        latest.max_bend_error
    );
}

#[test]
fn ogc_tight_garment_capsule_contact_is_penetration_free() {
    let capsule_a = Vec3::new(0.0, 0.15, 0.0);
    let capsule_b = Vec3::new(0.0, -0.15, 0.0);
    let core_radius = 0.075_f32;
    let ogc_offset = 0.004_f32;
    let min_allowed_radius = core_radius + ogc_offset;

    let obstacles = vec![OgcObstacle::Capsule {
        id: 1,
        a: capsule_a,
        b: capsule_b,
        radius: core_radius,
        offset: 0.0,
        layer: 0,
        friction: 0.3,
    }];
    let ogc_cfg = OgcConfig {
        default_offset: ogc_offset,
        trust_region_fraction: 0.45,
        min_trust_region: 0.003,
        barrier_weight: 1.0,
        projection_iterations: 6,
        self_contact_friction: 0.25,
    };
    let ogc = OgcSolver::new(ogc_cfg);

    // Spawn a ring of tight garment vertices intentionally inside the offset radius.
    let count = 24usize;
    let mut positions = Vec::with_capacity(count);
    for i in 0..count {
        let theta = (i as f32 / count as f32) * TAU;
        let r = core_radius - 0.006; // penetrating 10 mm inside offset shell
        positions.push(Vec3::new(r * theta.cos(), 0.0, r * theta.sin()));
    }
    let prev = positions.clone();
    let mut solver = AvbdSolver::new(
        positions,
        0.01,
        AvbdParams {
            gravity: Vec3::ZERO,
            iterations: 6,
            ..AvbdParams::default()
        },
    )
    .expect("solver");

    // Pull vertices inward with tight hoop springs to stress-test OGC!
    for i in 0..count {
        let next = (i + 1) % count;
        let tight_rest = solver.positions[i].distance(solver.positions[next]) * 0.85;
        solver.push_distance_constraint(DistanceConstraint::cloth_stretch(
            i, next, tight_rest, 500.0,
        ));
    }
    solver.rebuild_topology().expect("rebuild");

    let mut contacts = Vec::new();
    for _ in 0..30 {
        solver.step(DEFAULT_FIXED_DT, &obstacles, Some(&ogc_cfg));
        let pinned = solver.hard_pinned_mask().to_vec();
        let stats = ogc.project_penetration_free(
            &mut solver.positions,
            &prev,
            &pinned,
            &obstacles,
            &mut contacts,
        );
        assert!(
            stats.max_penetration_after <= 1e-5,
            "residual penetration detected: {}",
            stats.max_penetration_after
        );
        solver.sync_velocities_after_projection(DEFAULT_FIXED_DT);
    }

    for (i, &p) in solver.positions.iter().enumerate() {
        let radial = Vec3::new(p.x, 0.0, p.z).length();
        assert!(
            radial + 1e-5 >= min_allowed_radius,
            "vertex {i} penetrated capsule offset shell: radial={radial} < min={min_allowed_radius}"
        );
    }
}

#[test]
fn ogc_resolves_stacked_cloth_layer_separation_and_primitives() {
    let ogc = OgcSolver::new(OgcConfig::default());
    let inner_positions = vec![
        Vec3::new(-0.2, 0.0, -0.2),
        Vec3::new(0.2, 0.0, -0.2),
        Vec3::new(0.0, 0.0, 0.2),
    ];
    let inner_tris = vec![[0, 1, 2]];
    let mut outer_positions = vec![Vec3::new(0.0, 0.0005, 0.0)];
    let outer_pinned = vec![false];

    let resolutions = ogc.resolve_layered_cloth_contact(
        &inner_positions,
        &inner_tris,
        &mut outer_positions,
        &outer_pinned,
        0.005,
    );
    assert_eq!(resolutions, 1);
    assert!(outer_positions[0].y >= 0.0049);

    // Check Sphere, Plane, and Triangle obstacle queries return negative distance inside.
    let sphere = OgcObstacle::Sphere {
        id: 2,
        center: Vec3::ZERO,
        radius: 0.1,
        offset: 0.01,
        layer: 0,
        friction: 0.2,
    };
    assert!(
        sphere
            .query_point(Vec3::new(0.05, 0.0, 0.0), 0.0)
            .unwrap()
            .signed_distance
            < 0.0
    );

    let plane = OgcObstacle::Plane {
        id: 3,
        point: Vec3::ZERO,
        normal: Vec3::Y,
        offset: 0.01,
        layer: 0,
        friction: 0.4,
    };
    assert!(
        plane
            .query_point(Vec3::new(0.0, 0.002, 0.0), 0.0)
            .unwrap()
            .signed_distance
            < 0.0
    );

    let tri = OgcObstacle::Triangle {
        id: 4,
        a: inner_positions[0],
        b: inner_positions[1],
        c: inner_positions[2],
        thickness: 0.004,
        offset: 0.002,
        layer: 0,
        friction: 0.3,
    };
    assert!(
        tri.query_point(Vec3::new(0.0, 0.001, 0.0), 0.0)
            .unwrap()
            .signed_distance
            < 0.0
    );
}

#[test]
fn garter_strap_skindentation_profile_conserves_local_volume_and_area_stretch() {
    let capsule = ThighCapsuleProxy::new(
        42,
        Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(0.0, -0.2, 0.0),
        0.08,
    );
    let mut strap = GarterStrapRig::circular_loop("thigh_strap", &capsule, 0.5, 0.015, 12.0)
        .expect("strap builds");
    strap.bulge_spread_factor = 1.8;
    strap.samples = 64;
    strap.cached_centerline = strap.evaluate_centerline(&capsule).expect("centerline");

    // Sample a dense axial strip along the thigh surface at angle 0.
    let rows = 81usize;
    let cols = 3usize;
    let mut rest_positions = Vec::with_capacity(rows * cols);
    let mut deformed_positions = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        let y = -0.08 + (r as f32 / (rows - 1) as f32) * 0.16;
        for c in 0..cols {
            let angle = (c as f32 - 1.0) * 0.08;
            let t = ((0.2 - y) / 0.4).clamp(0.0, 1.0);
            let p_rest = capsule.surface_point(t, angle, 0.0);
            let p_def = capsule.surface_point(t, angle, 0.002); // mild radial stretch
            rest_positions.push(p_rest);
            deformed_positions.push(p_def);
        }
    }
    let mut triangles = Vec::new();
    for r in 0..(rows - 1) {
        for c in 0..(cols - 1) {
            let i00 = r * cols + c;
            let i10 = i00 + 1;
            let i01 = i00 + cols;
            let i11 = i01 + 1;
            triangles.push([i00, i10, i11]);
            triangles.push([i00, i11, i01]);
        }
    }

    let buffer = strap
        .compute_skindentation_buffer(
            1,
            &deformed_positions,
            &rest_positions,
            &triangles,
            &capsule,
        )
        .expect("buffer computes");

    // Center row (index 40, col 1) sits directly under the strap centerline.
    let center_idx = 40 * cols + 1;
    let center_v = buffer.vertices[center_idx];
    assert!(
        center_v.pressure > 0.9,
        "expected peak pressure under strap centerline, got {}",
        center_v.pressure
    );
    assert!(
        center_v.trough_depth >= buffer.max_trough_depth * 0.95,
        "trough should peak under strap centerline"
    );
    assert_eq!(center_v.bulge_weight, 0.0);
    assert!(center_v.signed_distance_to_strap < 0.0);

    // Adjacent flank vertex (~1.4 * half_width away from centerline) must show positive bulge.
    let flank_idx = (40 + 14) * cols + 1; // +0.028 m axial offset
    let flank_v = buffer.vertices[flank_idx];
    assert!(
        flank_v.bulge_weight > 0.0,
        "expected positive adjacent bulge flanking strap, got {}",
        flank_v.bulge_weight
    );
    assert_eq!(flank_v.trough_depth, 0.0);

    // Far-away vertex (~0.08 m away) must be undisturbed.
    let far_v = buffer.vertices[1];
    assert_eq!(far_v.pressure, 0.0);
    assert_eq!(far_v.trough_depth, 0.0);
    assert_eq!(far_v.bulge_weight, 0.0);

    // Volume balance check: integral of bulge closely cancels integral of trough.
    let sum_trough: f32 = buffer.vertices.iter().map(|v| v.trough_depth).sum();
    let sum_bulge: f32 = buffer.vertices.iter().map(|v| v.bulge_weight).sum();
    let vol_ratio = sum_bulge / sum_trough.max(1e-6);
    assert!(
        (vol_ratio - 1.0).abs() < 0.12,
        "local volume ratio should stay near 1.0, got {vol_ratio} (bulge={sum_bulge}, trough={sum_trough})"
    );

    // Every area stretch must stay finite and within optical bounds.
    for v in &buffer.vertices {
        assert!(v.area_stretch.is_finite());
        assert!((MIN_AREA_STRETCH..=MAX_AREA_STRETCH).contains(&v.area_stretch));
        assert!((0.0..=1.0).contains(&v.pressure));
    }
}

#[test]
fn jiggle_energy_decays_monotonically_at_rest_and_responds_to_impulse() {
    let mut chain = SoftTissueJiggleChain::linear_chain(
        "soft_chain",
        Vec3::ZERO,
        Vec3::new(0.0, -0.08, 0.0),
        3,
        0.15,
    );
    chain.linear_stiffness = 140.0;
    chain.linear_damping = 2.8;
    chain.angular_stiffness = 90.0;
    chain.angular_damping = 1.6;
    chain.gravity = Vec3::ZERO;

    // Apply moderate impulse and initial angular velocity.
    chain.apply_velocity_impulse(0, Vec3::new(0.4, 0.0, 0.2));
    chain.apply_velocity_impulse(1, Vec3::new(-0.3, 0.0, 0.15));
    chain.nodes[0].angular_velocity = Vec3::new(0.5, 0.0, -0.3);

    let peak_disp_before = chain.nodes[0].position;
    let mut prev_energy = chain.total_mechanical_energy();
    assert!(prev_energy > 0.0);

    let mut max_disp = 0.0_f32;
    for step in 0..360 {
        chain.step_fixed(DEFAULT_FIXED_DT);
        let energy = chain.total_mechanical_energy();
        assert!(
            energy <= prev_energy + 1e-6,
            "energy increased at step {step}: prev={prev_energy} curr={energy}"
        );
        prev_energy = energy;
        max_disp = max_disp.max(chain.nodes[0].position.distance(peak_disp_before));
    }

    assert!(max_disp > 0.005, "impulse should cause measurable motion");
    assert!(
        prev_energy < 1e-4,
        "chain should settle cleanly to rest, remaining energy={prev_energy}"
    );
}

#[test]
fn jiggle_clamps_extreme_impulse_and_resets_on_timestamp_gap() {
    let mut chain = SoftTissueJiggleChain::linear_chain(
        "clamp_test",
        Vec3::ZERO,
        Vec3::new(0.0, -0.1, 0.0),
        2,
        0.1,
    );
    chain.nodes[0].max_stretch_ratio = 1.25;
    chain.nodes[0].max_angle_rad = 0.5;
    chain.apply_velocity_impulse(0, Vec3::new(500.0, -300.0, 400.0));
    chain.nodes[0].angular_velocity = Vec3::new(80.0, 40.0, -60.0);

    chain.step_fixed(DEFAULT_FIXED_DT);
    let dist = chain.nodes[0].position.distance(chain.root_position);
    let max_dist = chain.nodes[0].rest_length * chain.nodes[0].max_stretch_ratio;
    assert!(
        dist <= max_dist + 1e-5,
        "stretch clamp violated: dist={dist} > max={max_dist}"
    );
    assert!(
        chain.nodes[0].angular_offset.length() <= chain.nodes[0].max_angle_rad + 1e-5,
        "angular clamp violated"
    );

    // Timestamp gap > 100 ms triggers safety reset.
    let did_reset = chain.step(0.15);
    assert!(did_reset, "delta > 100 ms must trigger safety reset");
    assert_eq!(chain.reset_count, 1);
    assert_eq!(chain.nodes[0].velocity, Vec3::ZERO);
    assert_eq!(chain.nodes[0].angular_velocity, Vec3::ZERO);
    assert!(
        chain.nodes[0]
            .position
            .distance(chain.root_position + chain.nodes[0].rest_local_offset)
            < 1e-6
    );
}

#[test]
fn jiggle_volume_cage_and_6dof_descriptor_validation() {
    let mut chain = SoftTissueJiggleChain::linear_chain(
        "cage_test",
        Vec3::ZERO,
        Vec3::new(0.0, -0.05, 0.0),
        4,
        0.1,
    );
    chain.nodes[0].position = Vec3::new(0.0, 0.0, 0.0);
    chain.nodes[1].position = Vec3::new(0.1, 0.0, 0.0);
    chain.nodes[2].position = Vec3::new(0.0, 0.1, 0.0);
    chain.nodes[3].position = Vec3::new(0.0, 0.0, 0.1);
    let rest_vol = SoftTissueCage::signed_volume(
        chain.nodes[0].position,
        chain.nodes[1].position,
        chain.nodes[2].position,
        chain.nodes[3].position,
    );
    let cage = SoftTissueCage {
        tetrahedra: vec![VolumeTetrahedron {
            indices: [0, 1, 2, 3],
            rest_volume: rest_vol,
        }],
        stiffness: 0.9,
    };
    // Squash node 3 inward and confirm cage restores volume toward rest_vol.
    chain.nodes[3].position = Vec3::new(0.0, 0.0, 0.04);
    let squashed = SoftTissueCage::signed_volume(
        chain.nodes[0].position,
        chain.nodes[1].position,
        chain.nodes[2].position,
        chain.nodes[3].position,
    );
    for _ in 0..10 {
        cage.preserve_volume(&mut chain.nodes);
    }
    let restored = SoftTissueCage::signed_volume(
        chain.nodes[0].position,
        chain.nodes[1].position,
        chain.nodes[2].position,
        chain.nodes[3].position,
    );
    assert!((restored - rest_vol).abs() < (squashed - rest_vol).abs());

    let valid = SpringJoint6DofDescriptor {
        name: "thigh_secondary_0".to_owned(),
        parent_bone_index: 1,
        child_bone_index: 2,
        position: [0.0, -0.05, 0.0],
        rotation_euler_xyz: [0.0, 0.0, 0.0],
        linear_limit_min: [-0.02, -0.02, -0.02],
        linear_limit_max: [0.02, 0.02, 0.02],
        angular_limit_min: [-0.4, -0.4, -0.4],
        angular_limit_max: [0.4, 0.4, 0.4],
        linear_spring_stiffness: [120.0, 120.0, 120.0],
        angular_spring_stiffness: [80.0, 80.0, 80.0],
        linear_damping: 2.0,
        angular_damping: 1.5,
        mass: 0.2,
        gravity_scale: 1.0,
    };
    assert!(valid.validate().is_ok());

    let mut invalid = valid.clone();
    invalid.linear_limit_min[0] = 0.05;
    assert!(invalid.validate().is_err());
}

#[test]
fn headless_bevy_plugin_steps_avian_collider_cloth_strap_and_jiggle() {
    let mut app = build_headless_avbd_app();

    // Spawn a real avian3d capsule collider acting as a thigh proxy.
    let capsule_entity = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 0.0, 0.0),
            Collider::capsule(0.075, 0.30),
            ThighCapsuleColliderProxy::new(0.0035, 1.0),
        ))
        .id();

    let capsule_proxy = ThighCapsuleProxy::new(
        capsule_entity.to_bits(),
        Vec3::new(0.0, 0.15, 0.0),
        Vec3::new(0.0, -0.15, 0.0),
        0.075,
    );
    let mut strap = GarterStrapRig::circular_loop("plugin_strap", &capsule_proxy, 0.5, 0.015, 10.0)
        .expect("strap builds");
    strap.capsule_entity = Some(capsule_entity);
    let strap_entity = app.world_mut().spawn(strap).id();

    // Build a cloth panel positioned close to the capsule surface.
    let (mut solver, tris) = AvbdSolver::grid_panel(
        ClothPanelSpec {
            cols: 4,
            rows: 4,
            spacing: 0.04,
            origin: Vec3::new(-0.06, 0.06, 0.076),
            vertex_mass: 0.01,
            stretch_stiffness: 300.0,
            bend_stiffness: 4.0,
        },
        AvbdParams::default(),
    )
    .expect("grid panel");
    solver.push_pin_constraint(PinConstraint::hard_pin(0, solver.positions[0]));
    solver.push_pin_constraint(PinConstraint::hard_pin(3, solver.positions[3]));
    solver.rebuild_topology().expect("topology");

    let cloth_entity = app
        .world_mut()
        .spawn((
            AvbdClothMesh::new(solver, tris),
            ClothContactField {
                config: OgcConfig {
                    default_offset: 0.002,
                    ..OgcConfig::default()
                },
                ..ClothContactField::default()
            },
            SkindentationSurface {
                strap_entity: Some(strap_entity),
                capsule_entity: Some(capsule_entity),
                ..SkindentationSurface::default()
            },
        ))
        .id();

    let mut jiggle = SoftTissueJiggleChain::linear_chain(
        "plugin_jiggle",
        Vec3::ZERO,
        Vec3::new(0.0, -0.06, 0.0),
        2,
        0.1,
    );
    jiggle.apply_velocity_impulse(0, Vec3::new(0.2, 0.0, 0.0));
    let jiggle_entity = app.world_mut().spawn((Transform::default(), jiggle)).id();

    // Step FixedPostUpdate explicitly to execute PhysicsSystems + AvbdClothSystems.
    for _ in 0..8 {
        app.world_mut().run_schedule(FixedPostUpdate);
    }

    let field = app
        .world()
        .get::<ClothContactField>(cloth_entity)
        .expect("contact field");
    assert!(
        !field.obstacles.is_empty(),
        "avian3d capsule collider should sync into ClothContactField"
    );
    assert!(field.last_stats.max_penetration_after <= 1e-5);

    let cloth = app
        .world()
        .get::<AvbdClothMesh>(cloth_entity)
        .expect("cloth mesh");
    assert_eq!(cloth.solver.step_count, 8);
    assert!(cloth.last_stats.all_finite);

    let skin = app
        .world()
        .get::<SkindentationSurface>(cloth_entity)
        .expect("skindentation surface");
    assert_eq!(skin.buffer.vertices.len(), 16);
    assert!(skin.buffer.peak_pressure >= 0.0);

    let chain = app
        .world()
        .get::<SoftTissueJiggleChain>(jiggle_entity)
        .expect("jiggle chain");
    assert!(chain.nodes[0].position.is_finite());

    let plan = app.world().resource::<AvbdGpuDispatchPlan>();
    assert_eq!(plan.schema_version, 1);
    assert_eq!(plan.cloth_entity_count, 1);
    assert_eq!(plan.total_vertices, 16);
    assert_eq!(plan.total_skindentation_vertices, 16);
    assert!(!plan.color_passes.is_empty());
    assert_eq!(plan.buffers.len(), 7);
}
