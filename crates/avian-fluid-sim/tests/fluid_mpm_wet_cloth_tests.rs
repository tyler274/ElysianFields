//! Integration tests for `avian-fluid-sim`: spatial hash exactness, DFSPH stability
//! and buoyancy coupling, Mixed-MPM snow/elastoplastic/granular/fluid behavior,
//! two-way wet-cloth coupling, and headless Bevy `0.20.1` + `avian3d 0.8.0` plugin stepping.

use avian_fluid_sim::{
    AvianFluidSimConfig, AvianFluidSimPlugin, ClothVertexProxy, ClothWetnessBuffer, DfsphConfig,
    DfsphFluidVolume, DfsphSolver, FluidBoundaryCollider, FluidBoundaryShape, FluidGpuDispatchPlan,
    FluidTelemetry, FluidVolumeKind, GpuPassKind, MixedMpmConfig, MixedMpmMaterialMode,
    MixedMpmSolver, MixedMpmVolume, RigidBodyProxy, SpatialHashConfig, SpatialHashGrid,
    WetClothConfig, WetClothCoupler, WetClothCouplingTarget, WetClothEdge, WetClothParticles,
    WetClothState, cubic_spline_grad, cubic_spline_w, sample_boundary_particles,
};
use avian3d::PhysicsPlugins;
use avian3d::prelude::{Collider, Position, RigidBody, Rotation};
use bevy::MinimalPlugins;
use bevy::app::{App, FixedUpdate};
use bevy::math::{Quat, Vec3};
use bevy::time::{Fixed, Time};
use bevy::transform::TransformPlugin;

fn deterministic_points(count: usize) -> Vec<[f32; 3]> {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_unit = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed as f64 / u64::MAX as f64) as f32
    };
    (0..count)
        .map(|_| {
            [
                (next_unit() - 0.5) * 2.0,
                (next_unit() - 0.5) * 2.0,
                (next_unit() - 0.5) * 2.0,
            ]
        })
        .collect()
}

#[test]
fn spatial_hash_matches_brute_force_and_handles_collisions() {
    let points = deterministic_points(240);
    // Intentionally small table size forces heavy hash collisions.
    let cfg = SpatialHashConfig {
        cell_size: 0.25,
        table_size: 16,
        max_neighbors: 64,
    };
    let mut grid = SpatialHashGrid::with_capacity(cfg, points.len()).expect("valid grid config");
    grid.rebuild(&points);

    let layout = grid.gpu_buffer_layout();
    assert_eq!(layout.table_size, 16);
    assert_eq!(layout.particle_count, 240);
    assert!(layout.total_bytes() > 0);

    let mut found = Vec::new();
    let radii = [0.12_f32, 0.25, 0.42];
    for &radius in &radii {
        let r_sq = radius * radius;
        for &query in points.iter().take(40) {
            grid.query_neighbors(query, radius, &mut found);
            found.sort_unstable();

            let mut expected: Vec<usize> = points
                .iter()
                .enumerate()
                .filter_map(|(idx, &p)| {
                    let dx = p[0] - query[0];
                    let dy = p[1] - query[1];
                    let dz = p[2] - query[2];
                    if dx * dx + dy * dy + dz * dz <= r_sq {
                        Some(idx)
                    } else {
                        None
                    }
                })
                .collect();
            expected.sort_unstable();

            assert_eq!(
                found, expected,
                "spatial hash mismatch for radius {radius} at {query:?}"
            );
        }
    }

    // Verify bounded iteration enforces exact cap without duplicates.
    let mut bounded = Vec::new();
    grid.for_each_neighbor_bounded(points[0], 1.0, 7, |idx, _pos, _d_sq| {
        bounded.push(idx);
    });
    assert!(bounded.len() <= 7);
    let unique_len = {
        let mut copy = bounded.clone();
        copy.sort_unstable();
        copy.dedup();
        copy.len()
    };
    assert_eq!(unique_len, bounded.len());

    // Deterministic rebuild check.
    let first_sorted = grid.sorted_indices().to_vec();
    grid.rebuild(&points);
    assert_eq!(first_sorted, grid.sorted_indices());
}

#[test]
fn cubic_spline_kernel_support_and_symmetry() {
    let h = 0.2_f32;
    assert!(cubic_spline_w(0.0, h) > cubic_spline_w(0.08, h));
    assert!(cubic_spline_w(0.08, h) > cubic_spline_w(0.15, h));
    assert_eq!(cubic_spline_w(h, h), 0.0);
    assert_eq!(cubic_spline_w(h + 0.05, h), 0.0);

    let g_pos = cubic_spline_grad([0.07, -0.03, 0.02], h);
    let g_neg = cubic_spline_grad([-0.07, 0.03, -0.02], h);
    for axis in 0..3 {
        assert!((g_pos[axis] + g_neg[axis]).abs() < 1e-4);
    }
    assert_eq!(cubic_spline_grad([0.0, 0.0, 0.0], h), [0.0; 3]);
}

#[test]
fn dfsph_stability_container_bounce_and_buoyancy_impulse() {
    let cfg = DfsphConfig {
        smoothing_length: 0.16,
        particle_radius: 0.04,
        rest_density: 1000.0,
        dynamic_viscosity: 0.04,
        surface_tension: 0.05,
        domain_min: Some([-0.4, 0.0, -0.4]),
        domain_max: Some([0.4, 1.2, 0.4]),
        ..DfsphConfig::default()
    };
    let mut solver = DfsphSolver::new(cfg).expect("valid dfsph config");
    solver.spawn_block([-0.16, 0.10, -0.16], [4, 4, 4], 0.08, [0.0, -0.5, 0.0]);
    assert_eq!(solver.particle_count(), 64);

    let floating_ball = RigidBodyProxy {
        id: 42,
        position: [0.0, 0.14, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        linear_velocity: [0.0, -0.2, 0.0],
        angular_velocity: [0.0; 3],
        mass: 2.0,
        shape: FluidBoundaryShape::Sphere { radius: 0.12 },
        is_dynamic: true,
    };

    let boundary_samples = sample_boundary_particles(&floating_ball, 0.08, cfg.smoothing_length);
    assert!(!boundary_samples.is_empty());
    solver.set_boundary_samples(boundary_samples);

    let mut total_buoyancy_y = 0.0_f32;
    let mut total_submerged = 0usize;
    let mut saw_container_contact = false;

    for _ in 0..45 {
        let impulses = solver.step(1.0 / 120.0, &[floating_ball]);
        let m = *solver.last_metrics();
        assert!(m.avg_density_error.is_finite());
        assert!(m.max_density_error.is_finite());
        assert!(m.avg_divergence_error.is_finite());
        assert!(m.kinetic_energy.is_finite());
        assert!(m.cfl_dt >= cfg.min_dt && m.cfl_dt <= cfg.max_dt);
        if m.boundary_contacts > 0 {
            saw_container_contact = true;
        }
        for imp in impulses {
            if imp.body_id == 42 {
                total_buoyancy_y += imp.linear_impulse[1];
                total_submerged += imp.submerged_particles;
            }
        }
    }

    assert!(
        saw_container_contact,
        "fluid should contact container or sphere"
    );
    assert!(
        total_submerged > 0,
        "dynamic sphere should interact with fluid"
    );
    assert!(
        total_buoyancy_y > 0.0,
        "buoyancy impulse should push dynamic sphere upward (+Y), got {total_buoyancy_y}"
    );

    // Every particle must remain finite and strictly inside the container bounds.
    let dmin = cfg.domain_min.expect("domain min");
    let dmax = cfg.domain_max.expect("domain max");
    for &pos in solver.positions() {
        for axis in 0..3 {
            assert!(pos[axis].is_finite());
            assert!(pos[axis] >= dmin[axis] - 1e-4);
            assert!(pos[axis] <= dmax[axis] + 1e-4);
        }
    }
    assert!(
        solver.last_metrics().avg_density_error < 0.25,
        "DFSPH density error drifted too high: {}",
        solver.last_metrics().avg_density_error
    );
}

#[test]
fn mixed_mpm_snow_elastoplastic_granular_and_fluid_modes() {
    let modes = [
        MixedMpmMaterialMode::Snow,
        MixedMpmMaterialMode::Elastoplastic,
        MixedMpmMaterialMode::Granular,
        MixedMpmMaterialMode::Fluid,
    ];

    for mode in modes {
        let cfg = MixedMpmConfig {
            mode,
            grid_origin: [-0.8, 0.0, -0.8],
            grid_dims: [16, 16, 16],
            cell_size: 0.1,
            youngs_modulus: 6.0e4,
            fluid_stiffness: 2.0e3,
            max_substeps: 8,
            ..MixedMpmConfig::default()
        };
        let mut solver = MixedMpmSolver::new(cfg).expect("valid mpm config");
        solver.spawn_block([-0.2, 0.55, -0.2], [3, 3, 3], 0.06, 400.0, [0.0, -1.5, 0.0]);
        let start_y: f32 = solver
            .particles()
            .iter()
            .map(|p| p.position[1])
            .sum::<f32>()
            / 27.0;

        let floor_sphere = RigidBodyProxy {
            id: 7,
            position: [0.0, 0.25, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            linear_velocity: [0.0; 3],
            angular_velocity: [0.0; 3],
            mass: 5.0,
            shape: FluidBoundaryShape::Sphere { radius: 0.12 },
            is_dynamic: true,
        };

        for step_idx in 0..25 {
            let _ = solver.step(1.0 / 60.0, &[floor_sphere]);
            let m = *solver.last_metrics();
            assert!(m.substeps >= 1 && m.substeps <= cfg.max_substeps);
            assert!(
                m.mean_j.is_finite() && m.min_j > 0.05 && m.max_j < 5.0,
                "mode {mode:?} step {step_idx} bad Jacobian: {m:?}"
            );
            assert!(m.max_speed.is_finite() && m.max_speed <= cfg.max_speed + 1e-3);
            assert!(m.mean_abs_mixed_pressure.is_finite());
        }

        let end_y: f32 = solver
            .particles()
            .iter()
            .map(|p| p.position[1])
            .sum::<f32>()
            / 27.0;
        assert!(end_y < start_y, "mode {mode:?} should fall under gravity");

        let dmin = cfg.domain_min();
        let dmax = cfg.domain_max();
        for p in solver.particles() {
            for axis in 0..3 {
                assert!(p.position[axis].is_finite());
                assert!(p.position[axis] >= dmin[axis] - 1e-4);
                assert!(p.position[axis] <= dmax[axis] + 1e-4);
            }
        }
    }
}

#[test]
fn wet_cloth_absorption_wicking_drainage_mass_and_two_way_feedback() {
    let cfg = WetClothConfig {
        interaction_radius: 0.25,
        absorption_rate: 8.0,
        drainage_rate: 0.6,
        evaporation_rate: 0.2,
        capillary_diffusion_rate: 2.0,
        max_water_mass_per_vertex: 0.05,
        fluid_push_gain: 0.8,
        ..WetClothConfig::default()
    };
    let mut coupler = WetClothCoupler::new(cfg, 64).expect("valid wet cloth config");

    let vertices = vec![
        ClothVertexProxy {
            position: [0.0, 0.5, 0.0],
            velocity: [1.0, 0.0, 0.0],
            dry_mass: 0.1,
            normal: [0.0, 0.0, 1.0],
        },
        ClothVertexProxy {
            position: [0.4, 0.5, 0.0],
            velocity: [0.0, 0.0, 0.0],
            dry_mass: 0.1,
            normal: [0.0, 0.0, 1.0],
        },
    ];
    let edges = vec![WetClothEdge { a: 0, b: 1 }];
    let mut state = WetClothState::with_vertex_count(vertices.len());

    // Fluid particle sits right on vertex 0 with zero initial velocity.
    let p_pos = vec![[0.02, 0.5, 0.0]];
    let mut p_vel = vec![[0.0, 0.0, 0.0]];
    let p_mass = vec![0.05];

    let mut export = ClothWetnessBuffer::default();
    for _ in 0..20 {
        export = coupler
            .couple_step(
                1.0 / 60.0,
                [0.0, -9.81, 0.0],
                WetClothParticles {
                    positions: &p_pos,
                    velocities: &mut p_vel,
                    masses: &p_mass,
                    is_snow: false,
                },
                &vertices,
                &edges,
                &mut state,
            )
            .expect("couple step succeeds");
    }

    assert!(state.last_contact_count > 0);
    assert!(state.wetness[0] > 0.2, "vertex 0 should absorb liquid");
    assert!(
        state.wetness[1] > 0.0,
        "vertex 1 should wick moisture via capillary edge"
    );
    assert!(state.added_water_mass[0] > 0.0);
    assert!(state.effective_mass[0] > vertices[0].dry_mass);
    assert!(
        p_vel[0][0] > 0.0,
        "two-way coupling should accelerate contacting fluid particle toward cloth velocity"
    );

    // Export buffer bounds and WGSL byte packing.
    assert_eq!(export.vertex_count, 2);
    assert_eq!(export.wgsl_buffer_bytes().len(), 8);
    assert_eq!(export.wgsl_params_bytes().len(), 16);
    assert!(ClothWetnessBuffer::shader_define_contract().contains("WET_CLOTH"));
    for &w in &export.wetness {
        assert!((0.0..=1.0).contains(&w));
    }

    // Drainage phase with zero fluid particles must reduce wetness without leaving [0, 1].
    let wet_before_dry = state.wetness[0];
    let empty_pos: Vec<[f32; 3]> = Vec::new();
    let mut empty_vel: Vec<[f32; 3]> = Vec::new();
    let empty_mass: Vec<f32> = Vec::new();
    for _ in 0..60 {
        let buf = coupler
            .couple_step(
                1.0 / 60.0,
                [0.0, -9.81, 0.0],
                WetClothParticles {
                    positions: &empty_pos,
                    velocities: &mut empty_vel,
                    masses: &empty_mass,
                    is_snow: false,
                },
                &vertices,
                &edges,
                &mut state,
            )
            .expect("drainage step succeeds");
        for &w in &buf.wetness {
            assert!((0.0..=1.0).contains(&w));
        }
    }
    assert!(
        state.wetness[0] < wet_before_dry,
        "drainage + evaporation should lower wetness over time"
    );
}

#[test]
fn headless_bevy_avian_fluid_sim_plugin_steps_all_components() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        PhysicsPlugins::default(),
        AvianFluidSimPlugin,
    ));
    app.insert_resource(AvianFluidSimConfig {
        fixed_hz: 120.0,
        enabled: true,
        gravity: [0.0, -9.81, 0.0],
    });

    // Spawn a dynamic avian3d sphere floating above the lower fluid layer.
    let body_entity = app
        .world_mut()
        .spawn((
            RigidBody::Dynamic,
            Collider::sphere(0.10),
            Position(Vec3::new(0.0, 0.28, 0.0)),
            Rotation(Quat::IDENTITY),
            FluidBoundaryCollider::from_collider(101),
        ))
        .id();

    // Spawn DFSPH fluid volume.
    let mut dfsph = DfsphSolver::new(DfsphConfig {
        smoothing_length: 0.16,
        particle_radius: 0.04,
        domain_min: Some([-0.5, 0.0, -0.5]),
        domain_max: Some([0.5, 1.0, 0.5]),
        ..DfsphConfig::default()
    })
    .expect("dfsph solver");
    dfsph.spawn_block([-0.12, 0.08, -0.12], [3, 3, 3], 0.08, [0.0; 3]);
    let dfsph_entity = app
        .world_mut()
        .spawn((
            DfsphFluidVolume::new("basin", dfsph),
            FluidTelemetry::default(),
        ))
        .id();

    // Spawn Mixed-MPM snow volume.
    let mut mpm = MixedMpmSolver::new(MixedMpmConfig {
        mode: MixedMpmMaterialMode::Snow,
        grid_origin: [-0.6, 0.0, -0.6],
        grid_dims: [12, 12, 12],
        cell_size: 0.1,
        ..MixedMpmConfig::default()
    })
    .expect("mpm solver");
    mpm.spawn_block([-0.1, 0.5, -0.1], [2, 2, 2], 0.08, 300.0, [0.0; 3]);
    let mpm_entity = app
        .world_mut()
        .spawn((
            MixedMpmVolume::new("snow_drift", mpm),
            FluidTelemetry::default(),
        ))
        .id();

    // Spawn wet-cloth coupling target positioned directly at the fluid basin hem.
    let coupler = WetClothCoupler::new(WetClothConfig::default(), 64).expect("coupler");
    let cloth_entity = app
        .world_mut()
        .spawn(WetClothCouplingTarget::new(
            "garment_hem",
            coupler,
            vec![ClothVertexProxy {
                position: [-0.04, 0.08, -0.04],
                velocity: [0.0; 3],
                dry_mass: 0.08,
                normal: [0.0, 0.0, 1.0],
            }],
            Vec::new(),
        ))
        .id();

    app.world_mut()
        .insert_resource(Time::<Fixed>::from_seconds(1.0 / 120.0));

    // Run FixedUpdate with an explicit non-zero fixed timestep so every solver integrates.
    let step_dur = std::time::Duration::from_secs_f64(1.0 / 120.0);
    for _ in 0..8 {
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .advance_by(step_dur);
        app.world_mut().run_schedule(FixedUpdate);
    }

    assert!(
        app.world()
            .get::<FluidBoundaryCollider>(body_entity)
            .is_some()
    );

    let dfsph_tel = app
        .world()
        .get::<FluidTelemetry>(dfsph_entity)
        .expect("dfsph telemetry");
    assert_eq!(dfsph_tel.kind, Some(FluidVolumeKind::Dfsph));
    assert_eq!(dfsph_tel.ticks, 8);
    assert_eq!(dfsph_tel.particle_count, 27);
    assert!(
        dfsph_tel.dfsph.expect("dfsph metrics").kinetic_energy > 0.0,
        "DFSPH solver should accumulate kinetic energy under gravity"
    );

    let mpm_tel = app
        .world()
        .get::<FluidTelemetry>(mpm_entity)
        .expect("mpm telemetry");
    assert_eq!(mpm_tel.kind, Some(FluidVolumeKind::MixedMpm));
    assert_eq!(mpm_tel.ticks, 8);
    assert_eq!(mpm_tel.particle_count, 8);
    assert!(mpm_tel.mixed_mpm.is_some());

    let cloth = app
        .world()
        .get::<WetClothCouplingTarget>(cloth_entity)
        .expect("cloth target");
    assert_eq!(cloth.export_buffer.vertex_count, 1);
    assert!(cloth.export_buffer.wetness[0] > 0.0);

    let plan = app.world().resource::<FluidGpuDispatchPlan>();
    assert_eq!(plan.frame_tick, 8);
    assert!(plan.total_buffer_bytes > 0);
    assert!(
        plan.passes
            .iter()
            .any(|p| p.kind == GpuPassKind::DfsphDensitySolve)
    );
    assert!(
        plan.passes
            .iter()
            .any(|p| p.kind == GpuPassKind::MixedMpmP2G)
    );
    assert!(
        plan.passes
            .iter()
            .any(|p| p.kind == GpuPassKind::WetClothDrainage)
    );
}
