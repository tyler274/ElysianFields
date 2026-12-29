//! G148.30 E2E tests for `ef-cloth-hair-sim`: extreme-impulse cloth stability,
//! hosiery denier/garter/IPC bounds, and 120 Hz XPBD Cosserat hair conservation.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN, FIXED_DT,
    GARTER_MAX_SKINDENT_UM, GarmentPanel, HairNode, HairSolver, HairStrand, HairSupportZone,
    SimulationArenaBudget, clamp_denier, compute_triangle_area_stretch,
    evaluate_denier_base_opacity_bps, evaluate_garter_seam,
};

#[test]
fn cloth_solver_resists_nan_inf_and_extreme_impulses() {
    let mut solver = ClothSolver::new(SimulationArenaBudget::default());
    solver
        .add_panel(GarmentPanel {
            id: "skirt_front".to_owned(),
            thickness: 0.002,
            rest_uv_area: 0.25,
            vertices: vec![
                ClothVertex {
                    pos: [0.0, 1.0, 0.0],
                    prev_pos: [0.0, 1.0, 0.0],
                    inv_mass: 0.0,
                },
                ClothVertex {
                    pos: [0.2, 1.0, 0.0],
                    prev_pos: [0.2, 1.0, 0.0],
                    inv_mass: 0.0,
                },
                ClothVertex {
                    pos: [0.1, 0.8, 0.05],
                    prev_pos: [-1.0e37, 0.8, 0.05],
                    inv_mass: 1.0,
                },
            ],
            triangles: vec![[0, 1, 2]],
            edges: vec![
                ClothEdgeConstraint {
                    a: 0,
                    b: 2,
                    rest_length: 0.223_606_8,
                    compliance: 1.0e-5,
                },
                ClothEdgeConstraint {
                    a: 1,
                    b: 2,
                    rest_length: 0.223_606_8,
                    compliance: f32::MAX,
                },
            ],
        })
        .expect("valid panel");

    assert!(solver.step([f32::NAN, -9.81, 0.0], &[]).is_err());
    assert!(solver.step([0.0, f32::INFINITY, 0.0], &[]).is_err());

    let capsule = BodyCapsule {
        center_a: [0.1, 0.9, 0.0],
        center_b: [0.1, 0.7, 0.0],
        radius: 0.08,
    };
    solver
        .step([f32::MAX, -f32::MAX, 0.0], &[capsule])
        .expect("extreme finite gravity handled without panic");

    let panel = &solver.panels[0];
    assert_eq!(panel.vertices[0].pos, [0.0, 1.0, 0.0]);
    assert_eq!(panel.vertices[1].pos, [0.2, 1.0, 0.0]);
    for v in &panel.vertices {
        assert!(v.pos.iter().all(|c| c.is_finite()));
        assert!(v.prev_pos.iter().all(|c| c.is_finite()));
    }

    assert!(
        compute_triangle_area_stretch([f32::NAN, 0.0, 0.0], [0.0; 3], [1.0; 3], 1.0).is_finite()
    );
    assert!(compute_triangle_area_stretch([0.0; 3], [1.0; 3], [2.0; 3], 0.0).is_finite());
    assert!(compute_triangle_area_stretch([0.0; 3], [0.0; 3], [0.0; 3], 0.5) > 0.0);
}

#[test]
fn hosiery_denier_and_garter_seam_bounds_are_monotonic_and_clamped() {
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(u16::MAX), DENIER_MAX);
    let low = evaluate_denier_base_opacity_bps(10);
    let mid = evaluate_denier_base_opacity_bps(40);
    let high = evaluate_denier_base_opacity_bps(120);
    assert!(low <= mid && mid <= high);

    let seam = evaluate_garter_seam(u32::MAX, u32::MAX, u32::MAX);
    assert!(seam.skindentation_um <= GARTER_MAX_SKINDENT_UM);
}

#[test]
fn hair_120hz_xpbd_conserves_segment_lengths_and_unit_quats() {
    let seg_len = 0.04_f32;
    let mut solver = HairSolver::new(SimulationArenaBudget::default());
    let nodes: Vec<HairNode> = (0..6)
        .map(|i| {
            let y = 1.6 - (i as f32) * seg_len;
            HairNode {
                pos: [0.0, y, 0.05],
                prev_pos: [0.0, y, 0.05],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            }
        })
        .collect();
    solver
        .add_strand(HairStrand {
            support: HairSupportZone::Head,
            segment_length: seg_len,
            stretch_compliance: 1.0e-7,
            bend_compliance: 1.0e-5,
            nodes,
        })
        .expect("strand");

    let head = BodyCapsule {
        center_a: [0.0, 1.5, 0.0],
        center_b: [0.0, 1.6, 0.0],
        radius: 0.04,
    };
    for _ in 0..120 {
        solver
            .step([3.5, -9.81, 0.5], &[head], 8)
            .expect("120Hz step");
    }
    assert!((FIXED_DT - 1.0 / 120.0).abs() < 1.0e-6);

    let strand = &solver.strands[0];
    for node in &strand.nodes {
        assert!(node.pos.iter().all(|c| c.is_finite()));
        assert!(node.orientation_quat.iter().all(|c| c.is_finite()));
        let q_norm: f32 = node
            .orientation_quat
            .iter()
            .map(|c| c * c)
            .sum::<f32>()
            .sqrt();
        assert!((q_norm - 1.0).abs() < 1.0e-3);
    }
    for pair in strand.nodes.windows(2) {
        let dx = pair[1].pos[0] - pair[0].pos[0];
        let dy = pair[1].pos[1] - pair[0].pos[1];
        let dz = pair[1].pos[2] - pair[0].pos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        assert!(
            (dist - seg_len).abs() < 0.008,
            "segment length drifted: {dist} vs {seg_len}"
        );
    }
}
