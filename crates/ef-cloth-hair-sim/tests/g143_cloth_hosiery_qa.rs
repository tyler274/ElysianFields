//! G143 QA tests for `ef-cloth-hair-sim` XPBD cloth/hair stability,
//! hosiery transmittance/fishnet clamping, and IPC barrier bounds.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN,
    GarmentPanel, HosieryPreset, IpcBarrierParams, MAX_SUBSTEPS, SimulationArenaBudget,
    clamp_denier, compute_ipc_barrier_energy_bps, compute_triangle_area_stretch,
    evaluate_fishnet_coverage, evaluate_hosiery_transmittance, validate_ipc_barrier_params,
};

#[test]
fn cloth_solver_pins_vertices_rejects_bad_gravity_and_stays_finite() {
    let mut solver = ClothSolver::new(SimulationArenaBudget::default());
    let panel = GarmentPanel {
        id: "cape_strip".to_string(),
        thickness: 0.002,
        rest_uv_area: 0.25,
        vertices: vec![
            ClothVertex {
                pos: [0.0, 1.0, 0.0],
                prev_pos: [0.0, 1.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.0, 0.75, 0.0],
                prev_pos: [0.0, 0.75, 0.0],
                inv_mass: 1.0,
            },
        ],
        triangles: Vec::new(),
        edges: vec![ClothEdgeConstraint {
            a: 0,
            b: 1,
            rest_length: 0.25,
            compliance: 1.0e-4,
        }],
    };
    solver.add_panel(panel).expect("valid panel registers");

    assert!(solver.step([f32::NAN, -9.81, 0.0], &[]).is_err());

    let capsule = BodyCapsule {
        center_a: [0.0, 0.6, 0.0],
        center_b: [0.0, 0.8, 0.0],
        radius: 0.08,
    };
    for _ in 0..8 {
        solver
            .step([0.0, -9.81, 0.0], &[capsule])
            .expect("step succeeds");
    }
    assert_eq!(solver.panels[0].vertices[0].pos, [0.0, 1.0, 0.0]);
    assert!(
        solver.panels[0].vertices[1]
            .pos
            .iter()
            .all(|c| c.is_finite())
    );

    solver.substeps = MAX_SUBSTEPS + 1;
    assert!(solver.step([0.0, -9.81, 0.0], &[]).is_err());
}

#[test]
fn triangle_area_stretch_and_hosiery_optical_bounds_sanitize_inputs() {
    let bad =
        compute_triangle_area_stretch([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.5);
    assert_eq!(bad, 1.0);
    assert_eq!(
        compute_triangle_area_stretch([0.0; 3], [0.0; 3], [0.0; 3], 0.5),
        1.0e-6
    );
    let exact =
        compute_triangle_area_stretch([0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0);
    assert!((exact - 1.0).abs() < 1.0e-5);

    for preset in HosieryPreset::ALL {
        let params = preset.optical_params();
        let s = evaluate_hosiery_transmittance(f32::NAN, f32::INFINITY, &params);
        assert!(s.transmittance.is_finite() && (0.0..=1.0).contains(&s.transmittance));
        assert!(s.opacity.is_finite() && (0.0..=1.0).contains(&s.opacity));
        assert!(s.anisotropic_sheen.is_finite() && (0.0..=1.0).contains(&s.anisotropic_sheen));

        let f = evaluate_fishnet_coverage([f32::NAN, 0.5], [f32::INFINITY, 1.0], f32::NAN, &params);
        assert!(f.coverage.is_finite() && (0.0..=1.0).contains(&f.coverage));
        assert!(
            f.knot_bulge_normal_offset.is_finite()
                && (0.0..=1.0).contains(&f.knot_bulge_normal_offset)
        );
    }
}

#[test]
fn ipc_barrier_energy_and_denier_clamps_stay_bounded() {
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(u16::MAX), DENIER_MAX);

    let params = IpcBarrierParams {
        d_hat_um: 1_000,
        thickness_offset_um: 200,
    };
    assert!(validate_ipc_barrier_params(params).is_ok());
    assert!(compute_ipc_barrier_energy_bps(500, params) > 0);
    assert_eq!(compute_ipc_barrier_energy_bps(1_200, params), 0);

    let mut invalid = params;
    invalid.d_hat_um = 0;
    assert!(validate_ipc_barrier_params(invalid).is_err());
}
