//! Exhaustive deterministic property tests for `avian-avbd-cloth`.
//!
//! Validates every invariant modeled in `formal_proofs` across hundreds of
//! deterministic grid inputs and cross-checks against the live production
//! `AvbdSolver`, `OgcSolver`, `GarterStrapRig`, and `SoftTissueJiggleChain`.

use std::f32::consts::TAU;

use avian_avbd_cloth::formal_proofs::{
    AVIAN_AVBD_KANI_HARNESS_COUNT, JIGGLE_FIXED_DT_F64, STIFFNESS_DECADES,
    avbd_clamp_newton_step_f64, avbd_det_3x3_f64, avbd_solve_3x3_spd_f64,
    implicit_euler_energy_step_f64, ogc_project_capsule_radius_f32,
    skindentation_profile_from_kernel,
};
use avian_avbd_cloth::{
    AvbdParams, AvbdSolver, ClothPanelSpec, DEFAULT_FIXED_DT, DistanceConstraint, GarterStrapRig,
    OgcConfig, OgcObstacle, OgcSolver, PinConstraint, SoftTissueJiggleChain, ThighCapsuleProxy,
};
use bevy::math::Vec3;

#[test]
fn avbd_3x3_spd_grid_finite_and_bounded_under_extreme_stiffness_ratios() {
    assert_eq!(AVIAN_AVBD_KANI_HARNESS_COUNT, 5);

    let mut tested = 0usize;
    let coupling_factors = [-0.20_f64, -0.05, 0.0, 0.05, 0.20];
    let rhs_samples = [-1000.0_f64, -12.5, 0.0, 12.5, 1000.0];

    for &d0 in &STIFFNESS_DECADES {
        for &d1 in &STIFFNESS_DECADES {
            for &d2 in &[1.0e2_f64, 1.0e4, 1.0e7] {
                for &cf in &coupling_factors {
                    let c01 = cf * d0.min(d1);
                    let c02 = (-cf * 0.5) * d0.min(d2);
                    let c12 = (cf * 0.5) * d1.min(d2);
                    let a = [[d0, c01, c02], [c01, d1, c12], [c02, c12, d2]];

                    let det = avbd_det_3x3_f64(a);
                    assert!(det.is_finite() && det > 0.0, "non-SPD det={det}");

                    for &r in &rhs_samples {
                        let rhs = [r, -0.5 * r, 0.25 * r];
                        let sol = avbd_solve_3x3_spd_f64(a, rhs).expect("SPD solve must succeed");
                        assert!(sol[0].is_finite() && sol[1].is_finite() && sol[2].is_finite());

                        let m0 = d0 - (c01.abs() + c02.abs());
                        let m1 = d1 - (c01.abs() + c12.abs());
                        let m2 = d2 - (c02.abs() + c12.abs());
                        let min_margin = m0.min(m1).min(m2);
                        let rhs_inf = rhs[0].abs().max(rhs[1].abs()).max(rhs[2].abs());
                        let bound = (rhs_inf / min_margin) * 1.001 + 1.0e-9;

                        for &xi in &sol {
                            assert!(xi.abs() <= bound, "|{xi}| > {bound}");
                        }

                        // Residual check against original matrix A.
                        for (row_idx, row) in a.iter().enumerate() {
                            let ax = row[0] * sol[0] + row[1] * sol[1] + row[2] * sol[2];
                            let rel_err = (ax - rhs[row_idx]).abs() / (rhs_inf + 1.0);
                            assert!(rel_err < 1.0e-7, "relative residual too large: {rel_err}");
                        }
                        tested += 1;
                    }
                }
            }
        }
    }
    assert!(tested >= 1000, "expected >= 1000 SPD solve checks");

    // Verify zero/singular matrix is regularized safely without NaN/Inf.
    let zero_sol = avbd_solve_3x3_spd_f64([[0.0; 3]; 3], [1.0, -2.0, 3.0]);
    if let Some(x) = zero_sol {
        assert!(x.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn avbd_newton_step_clamp_and_live_solver_extreme_ratio_stability() {
    let vals = [-100.0_f64, -1.5, -0.25, 0.0, 0.25, 1.5, 100.0];
    let caps = [1.0e-4_f64, 0.01, 0.25, 2.0];
    for &cap in &caps {
        for &dx in &vals {
            for &dy in &vals {
                for &dz in &vals {
                    let clamped = avbd_clamp_newton_step_f64([dx, dy, dz], cap);
                    assert!(clamped.iter().all(|v| v.is_finite() && v.abs() <= cap));
                    let norm_sq =
                        clamped[0] * clamped[0] + clamped[1] * clamped[1] + clamped[2] * clamped[2];
                    assert!(norm_sq <= cap * cap * (1.0 + 1.0e-12) + 1.0e-18);
                }
            }
        }
    }

    // Live AvbdSolver coupled 1e7 strap + 1e2 cloth panel.
    let (mut solver, _tris) = AvbdSolver::grid_panel(
        ClothPanelSpec {
            cols: 4,
            rows: 4,
            spacing: 0.05,
            origin: Vec3::ZERO,
            vertex_mass: 0.02,
            stretch_stiffness: 1.0e2,
            bend_stiffness: 1.0,
        },
        AvbdParams::default(),
    )
    .expect("panel builds");
    solver.push_pin_constraint(PinConstraint::hard_pin(0, solver.positions[0]));
    solver.push_pin_constraint(PinConstraint::hard_pin(3, solver.positions[3]));
    for c in 0..3 {
        solver.push_distance_constraint(DistanceConstraint::strap(c, c + 1, 0.05, 1.0e7));
    }
    solver.rebuild_topology().expect("topology valid");
    for _ in 0..30 {
        let stats = solver.step(DEFAULT_FIXED_DT, &[], None);
        assert!(stats.all_finite);
    }
}

#[test]
fn ogc_capsule_non_penetration_exhaustive_grid_and_live_projection() {
    let distances = [
        0.0_f32, 0.0005, 0.02, 0.049, 0.05, 0.052, 0.08, 0.12, 0.5, 2.0,
    ];
    let radii = [0.0_f32, 0.01, 0.05, 0.09, 0.25];
    let offsets = [0.0_f32, 0.001, 0.005, 0.02];
    let extras = [0.0_f32, 0.002, 0.01];

    let mut tested = 0usize;
    for &d in &distances {
        for &r in &radii {
            for &o in &offsets {
                for &e in &extras {
                    let shell = r + o + e;
                    let (proj, signed_after) = ogc_project_capsule_radius_f32(d, r, o, e);
                    assert!(proj.is_finite() && signed_after.is_finite());
                    assert!(proj >= shell, "proj={proj} < shell={shell}");
                    assert!(signed_after >= 0.0);
                    if d >= shell {
                        assert_eq!(proj, d);
                    }
                    let (proj2, _) = ogc_project_capsule_radius_f32(proj, r, o, e);
                    assert_eq!(proj2, proj);
                    tested += 1;
                }
            }
        }
    }
    assert!(tested >= 600);

    // Live OgcSolver capsule projection over a dense 3D lattice including centerline points.
    let obs = vec![OgcObstacle::Capsule {
        id: 1,
        a: Vec3::new(0.0, 0.0, 0.0),
        b: Vec3::new(0.0, 0.4, 0.0),
        radius: 0.08,
        offset: 0.005,
        layer: 0,
        friction: 0.3,
    }];
    let cfg = OgcConfig {
        default_offset: 0.002,
        projection_iterations: 4,
        ..OgcConfig::default()
    };
    let solver = OgcSolver::new(cfg);

    let mut positions = Vec::new();
    for iy in 0..5 {
        let y = (iy as f32) * 0.1;
        for ir in 0..10 {
            let r = (ir as f32) * 0.015;
            for ia in 0..8 {
                let ang = (ia as f32 / 8.0) * TAU;
                positions.push(Vec3::new(r * ang.cos(), y, r * ang.sin()));
            }
        }
    }
    let prev = positions.clone();
    let pinned = vec![false; positions.len()];
    let mut contacts = Vec::new();
    let stats =
        solver.project_penetration_free(&mut positions, &prev, &pinned, &obs, &mut contacts);
    assert!(
        stats.max_penetration_after <= 1.0e-5,
        "residual penetration: {}",
        stats.max_penetration_after
    );
    let expected_shell = 0.08 + 0.005 + 0.002;
    for p in &positions {
        let axis_y = p.y.clamp(0.0, 0.4);
        let radial = Vec3::new(p.x, p.y - axis_y, p.z).length();
        assert!(
            radial + 1.0e-5 >= expected_shell,
            "vertex penetrated capsule shell: radial={radial} < {expected_shell}"
        );
    }
}

#[test]
fn skindentation_trough_and_bulge_bounds_grid_and_live_rig() {
    let mut tested = 0usize;
    let max_depths = [0.0_f32, 0.001, 0.0035, 0.008];
    let tensions = [0.0_f32, 0.25, 0.5, 1.0];
    let spreads = [0.5_f32, 1.2, 1.8];
    let ratios = [0.0_f32, 0.5, 1.0, 1.5];

    for &max_d in &max_depths {
        for &ten in &tensions {
            for &sp in &spreads {
                for &rat in &ratios {
                    let bulge_cap = (rat / sp) * max_d;
                    for iu in 0..=16 {
                        let u = (iu as f32) * 0.25;
                        let cos_sq = (0.5 * std::f32::consts::PI * u.min(1.0)).cos().powi(2);
                        let phase = ((u - 1.0) / sp).clamp(0.0, 1.0);
                        let sin_sq = (std::f32::consts::PI * phase).sin().powi(2);

                        let s = skindentation_profile_from_kernel(
                            u, cos_sq, sin_sq, ten, max_d, rat, sp,
                        );
                        assert!(s.trough_signed.is_finite() && s.trough_signed <= 0.0);
                        assert!(s.trough_signed >= -max_d);
                        assert!(s.trough_depth >= 0.0 && s.trough_depth <= max_d);
                        assert!(s.bulge.is_finite() && s.bulge >= 0.0);
                        assert!(s.bulge <= bulge_cap + 1.0e-7);
                        assert!(!(s.trough_depth > 0.0 && s.bulge > 0.0));
                        tested += 1;
                    }
                }
            }
        }
    }
    assert!(tested >= 3000);

    // Live GarterStrapRig skindentation buffer check.
    let capsule = ThighCapsuleProxy::new(1, Vec3::ZERO, Vec3::new(0.0, -0.5, 0.0), 0.09);
    let rig = GarterStrapRig::circular_loop("test_loop", &capsule, 0.5, 0.015, 10.0)
        .expect("strap rig builds");
    let mut rest = Vec::new();
    for iy in 0..41 {
        let t = 0.2 + (iy as f32 / 40.0) * 0.6;
        for ia in 0..6 {
            let ang = (ia as f32 / 6.0) * TAU;
            rest.push(capsule.surface_point(t, ang, 0.0));
        }
    }
    let buf = rig
        .compute_skindentation_buffer(0, &rest, &rest, &[], &capsule)
        .expect("skindentation buffer builds");
    let max_depth = capsule.skin_compliance.min(rig.max_trough_depth);
    let bulge_cap = (capsule.bulge_ratio / rig.bulge_spread_factor) * max_depth;
    for v in &buf.vertices {
        assert!(v.trough_depth.is_finite() && v.trough_depth >= 0.0);
        assert!(v.trough_depth <= max_depth + 1.0e-6);
        assert!(v.bulge_weight.is_finite() && v.bulge_weight >= 0.0);
        assert!(v.bulge_weight <= bulge_cap + 1.0e-6);
        assert!(!(-v.trough_depth < 0.0 && v.bulge_weight > 0.0));
    }
}

#[test]
fn jiggle_120hz_implicit_euler_energy_monotone_grid_and_live_chain() {
    let x_vals = [-1.0_f64, -0.1, 0.0, 0.1, 1.0];
    let v_vals = [-5.0_f64, -0.5, 0.0, 0.5, 5.0];
    let k_vals = [0.0_f64, 10.0, 180.0, 2000.0];
    let c_vals = [0.0_f64, 0.5, 3.5, 25.0];
    let m_vals = [0.02_f64, 0.1, 1.0];

    let mut tested = 0usize;
    for &x in &x_vals {
        for &v in &v_vals {
            for &k in &k_vals {
                for &c in &c_vals {
                    for &m in &m_vals {
                        let step =
                            implicit_euler_energy_step_f64(x, v, k, c, m, JIGGLE_FIXED_DT_F64);
                        assert!(step.det >= 1.0 && step.det.is_finite());
                        assert!(step.next_x.is_finite() && step.next_v.is_finite());
                        assert!(step.dissipation >= 0.0);
                        let slack = 1.0e-10 * (step.energy_before + 1.0);
                        assert!(
                            step.energy_after <= step.energy_before + slack,
                            "energy grew: {} -> {}",
                            step.energy_before,
                            step.energy_after
                        );
                        tested += 1;
                    }
                }
            }
        }
    }
    assert_eq!(tested, 1200);

    // Live SoftTissueJiggleChain multi-step energy decay at 120 Hz.
    let mut chain =
        SoftTissueJiggleChain::linear_chain("jiggle_test", Vec3::ZERO, Vec3::NEG_Y * 0.04, 3, 0.1);
    chain.apply_velocity_impulse(0, Vec3::new(0.4, 0.0, -0.2));
    chain.apply_velocity_impulse(1, Vec3::new(-0.3, 0.0, 0.3));
    let mut prev_energy = chain.total_mechanical_energy();
    for step_idx in 0..240 {
        chain.step_fixed(DEFAULT_FIXED_DT);
        let energy = chain.total_mechanical_energy();
        assert!(energy.is_finite());
        assert!(
            energy <= prev_energy + 1.0e-5,
            "step {step_idx}: energy grew {prev_energy} -> {energy}"
        );
        prev_energy = energy;
    }
    assert!(prev_energy < 0.01);
}
