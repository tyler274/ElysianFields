//! G141 integration QA tests for `ef-cloth-hair-sim` covering 120 Hz XPBD
//! Cosserat hair and cloth substep ceilings, non-finite parameter sanitization,
//! garter/denier bounds, area-stretch scaling, and deterministic replay.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN, FIXED_DT,
    GARTER_MAX_EDGE_BULGE_UM, GARTER_MAX_SKINDENT_UM, GarmentPanel, HOSIERY_BPS_MAX, HairNode,
    HairSolver, HairStrand, HairSupportZone, MAX_SUBSTEPS, SimError, SimulationArenaBudget,
    compute_triangle_area_stretch, evaluate_denier_base_opacity_bps,
    evaluate_denier_opacity_with_grazing_bps, evaluate_garter_seam,
};

fn build_strand() -> HairStrand {
    let seg = 0.045_f32;
    let nodes = (0..5)
        .map(|i| {
            let p = [0.0, -(i as f32) * seg, (i as f32) * 0.005];
            HairNode {
                pos: p,
                prev_pos: p,
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            }
        })
        .collect();
    HairStrand {
        support: HairSupportZone::Head,
        segment_length: seg,
        stretch_compliance: 1.0e-5,
        bend_compliance: 1.5e-4,
        nodes,
    }
}

fn build_panel() -> GarmentPanel {
    let diag = (0.18_f32 * 0.18_f32 + 0.18_f32 * 0.18_f32).sqrt();
    GarmentPanel {
        id: "skirt_panel".to_owned(),
        thickness: 0.002,
        rest_uv_area: 0.0324,
        vertices: vec![
            ClothVertex {
                pos: [0.0, 0.0, 0.0],
                prev_pos: [0.0, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.18, 0.0, 0.0],
                prev_pos: [0.18, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.0, -0.18, 0.0],
                prev_pos: [0.0, -0.18, 0.0],
                inv_mass: 1.0,
            },
            ClothVertex {
                pos: [0.18, -0.18, 0.0],
                prev_pos: [0.18, -0.18, 0.0],
                inv_mass: 1.0,
            },
        ],
        triangles: vec![[0, 2, 1], [1, 2, 3]],
        edges: vec![
            ClothEdgeConstraint {
                a: 0,
                b: 1,
                rest_length: 0.18,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 2,
                b: 3,
                rest_length: 0.18,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 0,
                b: 2,
                rest_length: 0.18,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 3,
                rest_length: 0.18,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 0,
                b: 3,
                rest_length: diag,
                compliance: 1.0e-5,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 2,
                rest_length: diag,
                compliance: 1.0e-5,
            },
        ],
    }
}

#[test]
fn hair_solver_120hz_substep_caps_damping_sanitization_and_determinism() {
    assert!((FIXED_DT - 1.0 / 120.0).abs() < 1.0e-7);

    let run = || {
        let mut solver = HairSolver::new(SimulationArenaBudget::default());
        solver.damping = f32::NAN;
        solver.collision_margin = f32::INFINITY;
        solver.add_strand(build_strand()).expect("add strand");

        let capsule = BodyCapsule {
            center_a: [0.0, -0.12, 0.05],
            center_b: [0.0, -0.12, -0.05],
            radius: 0.04,
        };
        for _ in 0..24 {
            solver
                .step([0.0, -9.81, 0.2], &[capsule], 4)
                .expect("step hair");
        }
        solver
    };

    let s1 = run();
    let s2 = run();
    assert_eq!(s1.strands, s2.strands);
    assert_eq!(s1.strands[0].nodes[0].pos, [0.0, 0.0, 0.0]);
    for n in &s1.strands[0].nodes {
        assert!(n.pos.iter().all(|c| c.is_finite()));
        let q = n.orientation_quat;
        let q_norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((q_norm - 1.0).abs() < 1.0e-4);
    }

    let mut bad = HairSolver::new(SimulationArenaBudget::default());
    bad.add_strand(build_strand()).expect("add strand");
    assert!(matches!(
        bad.step([0.0, -9.81, 0.0], &[], MAX_SUBSTEPS + 1),
        Err(SimError::InvalidInput(_))
    ));

    let mut nan_mass = build_strand();
    nan_mass.nodes[1].inv_mass = f32::NAN;
    assert!(matches!(
        bad.add_strand(nan_mass),
        Err(SimError::InvalidInput(_))
    ));
}

#[test]
fn cloth_solver_substep_bounds_sanitization_and_determinism() {
    let run = || {
        let mut solver = ClothSolver::new(SimulationArenaBudget::default());
        solver.damping = f32::NEG_INFINITY;
        solver.collision_margin = f32::NAN;
        solver.substeps = 4;
        solver.add_panel(build_panel()).expect("add panel");
        assert_eq!(solver.total_vertices(), 4);
        assert_eq!(solver.total_constraints(), 6);

        let capsule = BodyCapsule {
            center_a: [-0.1, -0.1, 0.03],
            center_b: [0.3, -0.1, 0.03],
            radius: 0.04,
        };
        for _ in 0..24 {
            solver
                .step([0.0, -9.81, 0.1], &[capsule])
                .expect("step cloth");
        }
        solver
    };

    let c1 = run();
    let c2 = run();
    assert_eq!(c1.panels, c2.panels);
    assert_eq!(c1.panels[0].vertices[0].pos, [0.0, 0.0, 0.0]);
    assert_eq!(c1.panels[0].vertices[1].pos, [0.18, 0.0, 0.0]);
    assert!(
        c1.panels[0]
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|c| c.is_finite()))
    );

    let mut over_substeps = ClothSolver::new(SimulationArenaBudget::default());
    over_substeps.substeps = MAX_SUBSTEPS + 1;
    assert!(matches!(
        over_substeps.step([0.0, -9.81, 0.0], &[]),
        Err(SimError::InvalidInput(_))
    ));

    let mut bad_panel = build_panel();
    bad_panel.vertices[2].inv_mass = -1.0;
    assert!(matches!(
        over_substeps.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
}

#[test]
fn garter_seam_denier_curve_and_triangle_area_stretch_invariants() {
    let zero_seam = evaluate_garter_seam(0, 10_000, 10_000);
    assert_eq!(zero_seam.skindentation_um, 0);
    assert_eq!(zero_seam.edge_bulge_um, 0);

    let max_seam = evaluate_garter_seam(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(max_seam.skindentation_um, GARTER_MAX_SKINDENT_UM);
    assert_eq!(max_seam.edge_bulge_um, GARTER_MAX_EDGE_BULGE_UM);

    assert_eq!(evaluate_denier_base_opacity_bps(DENIER_MIN), 1_800);
    assert_eq!(evaluate_denier_base_opacity_bps(DENIER_MAX), 9_800);

    let mut prev = 0_u16;
    for d in DENIER_MIN..=DENIER_MAX {
        let base = evaluate_denier_base_opacity_bps(d);
        let grazing = evaluate_denier_opacity_with_grazing_bps(d, 0);
        assert!(base >= prev);
        assert!(grazing >= base && grazing <= HOSIERY_BPS_MAX);
        prev = base;
    }

    let rest = 0.5_f32;
    let s1 = compute_triangle_area_stretch([0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], rest);
    let s2 = compute_triangle_area_stretch([0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], rest);
    assert_eq!(s1, s2);
    assert!((s1 - 2.0).abs() < 1.0e-5);
}
