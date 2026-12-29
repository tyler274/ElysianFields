#![forbid(unsafe_code)]
//! End-to-end invariant tests for `avian-fluid-sim`:
//! cubic-spline kernel/gradient `NaN`/`1e25` regression guard, boundary shape
//! SDF stability on huge vectors, DFSPH solver non-finite `dt` resilience, and
//! pure-integer particle pool / rain runoff conservation at `u32::MAX`/`u16::MAX`.

use avian_fluid_sim::{
    DfsphConfig, DfsphSolver, FLUID_BPS_SCALE, FluidBoundaryShape, FluidParticlePoolState,
    MAX_FLUID_PARTICLE_POOL_CAP, cubic_spline_grad, cubic_spline_w, spawn_particles_bounded_pure,
    step_wetness_rain_and_evap_pure,
};

#[test]
fn cubic_spline_and_boundary_sdf_handle_nan_and_1e25_without_poisoning() {
    assert_eq!(cubic_spline_w(f32::NAN, 0.12), 0.0);
    assert_eq!(cubic_spline_w(0.05, f32::NAN), 0.0);
    assert_eq!(cubic_spline_w(1.0e25, 0.12), 0.0);
    assert_eq!(cubic_spline_w(0.05, f32::MAX), 0.0);
    assert_eq!(cubic_spline_grad([f32::NAN, 0.0, 0.0], 0.12), [0.0; 3]);
    assert_eq!(cubic_spline_grad([1.0e25, 0.0, 0.0], 0.12), [0.0; 3]);
    assert_eq!(cubic_spline_grad([0.05, 0.0, 0.0], f32::NAN), [0.0; 3]);

    let plane = FluidBoundaryShape::Plane {
        normal: [1.0e25, 0.0, 0.0],
    };
    let (d, n) = plane.signed_distance_and_normal([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    assert!(d.is_finite());
    assert!(n.iter().all(|c| c.is_finite()));
    let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    assert!((n_len - 1.0).abs() < 1.0e-4);

    let sphere = FluidBoundaryShape::Sphere { radius: 0.5 };
    let (sd, sn) =
        sphere.signed_distance_and_normal([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0e25, 0.0, 0.0]);
    assert!(sd.is_finite());
    assert!(sn.iter().all(|c| c.is_finite()));
}

#[test]
fn dfsph_solver_and_integer_fluid_pool_hold_conservation_bounds() {
    let mut solver = DfsphSolver::new(DfsphConfig::default()).expect("default dfsph");
    solver.push_particle([0.0, 0.5, 0.0], [1.0e25, f32::NAN, -1.0e25], 1.0);
    let _ = solver.step(f32::NAN, &[]);
    let _ = solver.step(0.016, &[]);
    assert!(solver.positions()[0].iter().all(|c| c.is_finite()));
    assert!(solver.velocities()[0].iter().all(|c| c.is_finite()));

    assert!(FluidParticlePoolState::new(0).is_err());
    assert!(FluidParticlePoolState::new(MAX_FLUID_PARTICLE_POOL_CAP + 1).is_err());
    let mut pool = FluidParticlePoolState::new(1024).expect("pool");
    let (granted, rejected) = pool.spawn(u32::MAX);
    assert_eq!(granted, 1024);
    assert_eq!(
        u64::from(granted) + u64::from(rejected),
        u64::from(u32::MAX)
    );
    assert!(pool.invariants_hold());
    let (next, g, r) = spawn_particles_bounded_pure(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!((next, g, r), (u32::MAX, 0, u32::MAX));

    let wet = step_wetness_rain_and_evap_pure(u16::MAX, u16::MAX, u16::MAX, u16::MAX);
    assert!(wet.conservation_verified);
    assert!(wet.next_wetness_bps <= FLUID_BPS_SCALE);
}
