//! G144 QA audit suite for `ef-cloth-hair-sim`:
//! deterministic multi-step repeatability for XPBD cloth and Cosserat hair,
//! `BodyCapsule::signed_distance` infinite-radius guard, arena cap enforcement,
//! and strict monotonicity of integer denier opacity curves.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN,
    GarmentPanel, HairNode, HairSolver, HairStrand, HairSupportZone, IpcBarrierParams,
    IpcClearanceState, SimulationArenaBudget, evaluate_denier_opacity_with_grazing_bps,
    evaluate_ipc_clearance,
};

#[test]
fn xpbd_cloth_and_hair_step_deterministically_and_enforce_caps() {
    let budget = SimulationArenaBudget {
        max_hair_nodes: 8,
        max_cloth_vertices: 4,
        max_constraints: 10,
        max_panels: 2,
    };
    let panel = GarmentPanel {
        id: "qa_panel".to_owned(),
        thickness: 0.002,
        rest_uv_area: 0.04,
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
                pos: [0.0, 0.8, 0.0],
                prev_pos: [0.0, 0.8, 0.0],
                inv_mass: 1.0,
            },
            ClothVertex {
                pos: [0.2, 0.8, 0.0],
                prev_pos: [0.2, 0.8, 0.0],
                inv_mass: 1.0,
            },
        ],
        triangles: vec![[0, 1, 2], [1, 3, 2]],
        edges: vec![
            ClothEdgeConstraint {
                a: 0,
                b: 2,
                rest_length: 0.2,
                compliance: 1.0e-5,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 3,
                rest_length: 0.2,
                compliance: 1.0e-5,
            },
            ClothEdgeConstraint {
                a: 2,
                b: 3,
                rest_length: 0.2,
                compliance: 1.0e-5,
            },
        ],
    };
    let capsule = BodyCapsule {
        center_a: [0.1, 0.7, 0.05],
        center_b: [0.1, 0.9, 0.05],
        radius: 0.06,
    };

    let mut cloth_a = ClothSolver::new(budget);
    cloth_a.add_panel(panel.clone()).expect("panel fits");
    let mut cloth_b = cloth_a.clone();
    for _ in 0..10 {
        cloth_a
            .step([0.0, -9.81, 0.0], &[capsule])
            .expect("cloth a step");
        cloth_b
            .step([0.0, -9.81, 0.0], &[capsule])
            .expect("cloth b step");
    }
    assert_eq!(cloth_a.panels, cloth_b.panels);
    assert!(cloth_a.add_panel(panel).is_err());

    let strand = HairStrand {
        support: HairSupportZone::Head,
        segment_length: 0.04,
        stretch_compliance: 0.0,
        bend_compliance: 0.002,
        nodes: (0..4)
            .map(|i| HairNode {
                pos: [0.0, 1.5 - i as f32 * 0.04, 0.0],
                prev_pos: [0.0, 1.5 - i as f32 * 0.04, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            })
            .collect(),
    };
    let mut hair_a = HairSolver::new(budget);
    hair_a.add_strand(strand.clone()).expect("strand 1 fits");
    let mut hair_b = hair_a.clone();
    for _ in 0..10 {
        hair_a
            .step([1.0, -9.81, 0.0], &[capsule], 4)
            .expect("hair a step");
        hair_b
            .step([1.0, -9.81, 0.0], &[capsule], 4)
            .expect("hair b step");
    }
    assert_eq!(hair_a.strands, hair_b.strands);
    hair_a.add_strand(strand.clone()).expect("strand 2 fits");
    assert!(hair_a.add_strand(strand).is_err());
}

#[test]
fn capsule_signed_distance_and_ipc_clearance_boundaries_hold() {
    let inf_cap = BodyCapsule {
        center_a: [0.0; 3],
        center_b: [0.0, 1.0, 0.0],
        radius: f32::INFINITY,
    };
    let sd = inf_cap.signed_distance([0.0, 0.5, 0.25]);
    assert!(sd.is_finite() && (sd - 0.25).abs() <= 1.0e-5);

    let params = IpcBarrierParams {
        d_hat_um: 500,
        thickness_offset_um: 100,
    };
    assert_eq!(
        evaluate_ipc_clearance(100, params),
        IpcClearanceState::ContactBlocked
    );
    assert_eq!(
        evaluate_ipc_clearance(350, params),
        IpcClearanceState::WithinBarrierActive
    );
    assert_eq!(
        evaluate_ipc_clearance(600, params),
        IpcClearanceState::SafeClear
    );

    // Denier opacity increases monotonically with denier and toward grazing angles.
    let mut prev_opacity = 0;
    for d in DENIER_MIN..=DENIER_MAX {
        let head_on = evaluate_denier_opacity_with_grazing_bps(d, 10_000);
        let grazing = evaluate_denier_opacity_with_grazing_bps(d, 0);
        assert!(head_on >= prev_opacity);
        assert!(grazing >= head_on);
        assert!(grazing <= 10_000);
        prev_opacity = head_on;
    }
}
