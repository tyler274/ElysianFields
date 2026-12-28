//! G142 integration QA tests for `ef-cloth-hair-sim` covering garter-strap
//! tension and skindentation bounds, IPC barrier energy/thickness clamps,
//! non-finite capsule/cloth recovery, and deterministic solver stepping.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN,
    GARTER_MAX_EDGE_BULGE_UM, GARTER_MAX_SKINDENT_UM, GARTER_MAX_STRAIN_BPS,
    GARTER_MAX_STRETCH_BPS, GarmentPanel, HOSIERY_BPS_MAX, IPC_MAX_BARRIER_ENERGY_BPS,
    IPC_MAX_DHAT_UM, IPC_MAX_OFFSET_UM, IPC_MIN_DHAT_UM, IpcBarrierError, IpcBarrierParams,
    IpcClearanceState, SimulationArenaBudget, clamp_denier, clamp_ipc_dhat_um,
    compute_ipc_barrier_energy_bps, compute_triangle_area_stretch,
    evaluate_denier_opacity_with_grazing_bps, evaluate_garter_seam, evaluate_ipc_clearance,
    validate_ipc_barrier_params,
};

#[test]
fn garter_seam_ipc_barrier_and_denier_monotonic_bounds() {
    let seam = evaluate_garter_seam(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(seam.clamped_strain_bps, GARTER_MAX_STRAIN_BPS);
    assert_eq!(seam.clamped_stretch_bps, GARTER_MAX_STRETCH_BPS);
    assert_eq!(seam.skindentation_um, GARTER_MAX_SKINDENT_UM);
    assert_eq!(seam.edge_bulge_um, GARTER_MAX_EDGE_BULGE_UM);

    let zero_seam = evaluate_garter_seam(0, 10_000, 5_000);
    assert_eq!(zero_seam.skindentation_um, 0);
    assert_eq!(zero_seam.edge_bulge_um, 0);

    assert_eq!(clamp_ipc_dhat_um(0), IPC_MIN_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(u32::MAX), IPC_MAX_DHAT_UM);
    assert_eq!(
        validate_ipc_barrier_params(IpcBarrierParams {
            d_hat_um: IPC_MIN_DHAT_UM - 1,
            thickness_offset_um: 100,
        }),
        Err(IpcBarrierError::InvalidDhat {
            value: IPC_MIN_DHAT_UM - 1
        })
    );
    assert_eq!(
        validate_ipc_barrier_params(IpcBarrierParams {
            d_hat_um: 500,
            thickness_offset_um: IPC_MAX_OFFSET_UM + 1,
        }),
        Err(IpcBarrierError::InvalidOffset {
            value: IPC_MAX_OFFSET_UM + 1
        })
    );

    let params = IpcBarrierParams::default();
    assert_eq!(
        evaluate_ipc_clearance(0, params),
        IpcClearanceState::ContactBlocked
    );
    assert_eq!(
        evaluate_ipc_clearance(300, params),
        IpcClearanceState::WithinBarrierActive
    );
    assert_eq!(
        evaluate_ipc_clearance(600, params),
        IpcClearanceState::SafeClear
    );
    assert_eq!(
        compute_ipc_barrier_energy_bps(i64::MIN, params),
        IPC_MAX_BARRIER_ENERGY_BPS
    );
    assert_eq!(compute_ipc_barrier_energy_bps(i64::MAX, params), 0);

    // Denier clamping and monotonic grazing opacity.
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(u16::MAX), DENIER_MAX);
    let mut prev = 0u16;
    for d in [0u16, 10, 20, 40, 80, 120, 500] {
        let head_on = evaluate_denier_opacity_with_grazing_bps(d, HOSIERY_BPS_MAX);
        let grazing = evaluate_denier_opacity_with_grazing_bps(d, 0);
        assert!(head_on >= prev);
        assert!(grazing >= head_on);
        assert!(grazing <= HOSIERY_BPS_MAX);
        prev = head_on;
    }
}

#[test]
fn cloth_solver_and_capsule_handle_non_finite_inputs_deterministically() {
    let cap = BodyCapsule {
        center_a: [0.0, 0.0, 0.0],
        center_b: [0.0, 1.0, 0.0],
        radius: 0.25,
    };
    let projected = cap.project_point([f32::NAN, f32::INFINITY, 0.0], f32::NAN);
    assert!(projected.iter().all(|c| c.is_finite()));

    let area_nan =
        compute_triangle_area_stretch([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0; 3], 1.0);
    assert_eq!(area_nan, 1.0);
    let area_neg = compute_triangle_area_stretch([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], -1.0);
    assert_eq!(area_neg, 1.0);

    let panel = GarmentPanel {
        id: "skindentation_band".to_owned(),
        thickness: 0.002,
        rest_uv_area: 0.25,
        vertices: vec![
            ClothVertex {
                pos: [0.0, 0.5, 0.3],
                prev_pos: [0.0, 0.5, 0.3],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.1, 0.5, 0.3],
                prev_pos: [0.1, 0.5, 0.3],
                inv_mass: 1.0,
            },
            ClothVertex {
                pos: [0.1, 0.4, 0.3],
                prev_pos: [0.1, 0.4, 0.3],
                inv_mass: 1.0,
            },
        ],
        triangles: vec![[0, 1, 2]],
        edges: vec![
            ClothEdgeConstraint {
                a: 0,
                b: 1,
                rest_length: 0.1,
                compliance: 0.0001,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 2,
                rest_length: 0.1,
                compliance: 0.0001,
            },
        ],
    };

    let mut sa = ClothSolver::new(SimulationArenaBudget::default());
    sa.damping = f32::NAN;
    sa.collision_margin = f32::INFINITY;
    sa.add_panel(panel.clone()).expect("add panel a");

    let mut sb = ClothSolver::new(SimulationArenaBudget::default());
    sb.damping = f32::NAN;
    sb.collision_margin = f32::INFINITY;
    sb.add_panel(panel).expect("add panel b");

    for _ in 0..8 {
        sa.step([0.0, -9.81, 0.0], &[cap]).expect("step a");
        sb.step([0.0, -9.81, 0.0], &[cap]).expect("step b");
    }
    assert_eq!(sa.panels, sb.panels);
    for v in &sa.panels[0].vertices {
        assert!(v.pos.iter().all(|c| c.is_finite()));
    }
    // Pinned vertex remains invariant.
    assert_eq!(sa.panels[0].vertices[0].pos, [0.0, 0.5, 0.3]);

    // Non-finite gravity fails closed.
    assert!(sa.step([f32::NAN, -9.81, 0.0], &[cap]).is_err());
}
