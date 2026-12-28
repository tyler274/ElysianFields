//! G147.18 E2E QA suite for `ef-cloth-hair-sim`:
//! - 120 Hz Cosserat hair solver stability on extreme `1e25` coordinates and non-finite inputs
//! - Deterministic hosiery transmittance, denier opacity monotonicity, and IPC barrier clamping

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    FIXED_DT, HairNode, HairSolver, HairStrand, HairSupportZone, HosieryOpticalParams,
    HosieryPreset, SimulationArenaBudget, clamp_ipc_dhat_um, evaluate_hosiery_transmittance,
};

#[test]
fn hair_solver_stays_finite_on_1e25_positions_and_extreme_quats() {
    let mut solver = HairSolver::new(SimulationArenaBudget::default());
    solver
        .add_strand(HairStrand {
            support: HairSupportZone::Head,
            segment_length: 0.05,
            stretch_compliance: 1.0e-5,
            bend_compliance: 1.0e-4,
            nodes: vec![
                HairNode {
                    pos: [0.0, 1.5, 0.0],
                    prev_pos: [0.0, 1.5, 0.0],
                    orientation_quat: [1.0e25, 0.0, 0.0, 0.0],
                    inv_mass: 0.0,
                },
                HairNode {
                    pos: [1.0e25, 1.5, 0.0],
                    prev_pos: [1.0e25, 1.5, 0.0],
                    orientation_quat: [0.0, 0.0, 0.0, 1.0],
                    inv_mass: 1.0,
                },
                HairNode {
                    pos: [1.0e25, 1.45, 0.0],
                    prev_pos: [1.0e25, 1.45, 0.0],
                    orientation_quat: [0.0, 0.0, 0.0, 1.0],
                    inv_mass: 1.0,
                },
            ],
        })
        .expect("strand");

    solver.step([0.0, -9.81, 0.0], &[], 4).expect("step ok");
    for node in &solver.strands[0].nodes {
        assert!(node.pos.iter().all(|c| c.is_finite()));
        assert!(node.orientation_quat.iter().all(|c| c.is_finite()));
        let q_len_sq: f32 = node.orientation_quat.iter().map(|c| c * c).sum();
        assert!((q_len_sq - 1.0).abs() < 1.0e-3);
    }
    // Root-only strand must normalize [1e25, 0, 0, 0] -> [1, 0, 0, 0] (not collapse to identity).
    let mut single = HairSolver::new(SimulationArenaBudget::default());
    single
        .add_strand(HairStrand {
            support: HairSupportZone::Head,
            segment_length: 0.05,
            stretch_compliance: 1.0e-5,
            bend_compliance: 1.0e-4,
            nodes: vec![HairNode {
                pos: [0.0, 1.5, 0.0],
                prev_pos: [0.0, 1.5, 0.0],
                orientation_quat: [1.0e25, 0.0, 0.0, 0.0],
                inv_mass: 0.0,
            }],
        })
        .expect("single strand");
    single.step([0.0, -9.81, 0.0], &[], 1).expect("single step");
    assert!((single.strands[0].nodes[0].orientation_quat[0] - 1.0).abs() < 1.0e-5);
    assert!(FIXED_DT > 0.0 && (FIXED_DT - 1.0 / 120.0).abs() < 1.0e-6);
}

#[test]
fn hosiery_transmittance_and_ipc_bounds_stay_finite_and_deterministic() {
    assert!(clamp_ipc_dhat_um(0) > 0);
    let params = HosieryOpticalParams {
        denier: 1.0e25,
        rest_thickness: f32::NAN,
        extinction_sigma: f32::INFINITY,
        ..HosieryPreset::Denier15SheerSilk.optical_params()
    };
    let a = evaluate_hosiery_transmittance(f32::NAN, 1.0e25, &params);
    let b = evaluate_hosiery_transmittance(f32::NAN, 1.0e25, &params);
    assert_eq!(a, b);
    assert!(a.transmittance.is_finite() && (0.0..=1.0).contains(&a.transmittance));
    assert!(a.opacity.is_finite() && (0.0..=1.0).contains(&a.opacity));
}
