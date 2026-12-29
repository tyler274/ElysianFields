#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, DENIER_MAX, DENIER_MIN, FIXED_DT,
    GARTER_MAX_EDGE_BULGE_UM, GARTER_MAX_SKINDENT_UM, GARTER_MAX_STRAIN_BPS,
    GARTER_MAX_STRETCH_BPS, GarmentPanel, GarterSeamEval, HOSIERY_BPS_MAX,
    HOSIERY_IPC_KANI_HARNESS_COUNT, HairNode, HairSolver, HairStrand, HairSupportZone,
    HosieryPreset, IPC_MAX_BARRIER_ENERGY_BPS, IPC_MAX_DHAT_UM, IPC_MAX_OFFSET_UM, IPC_MIN_DHAT_UM,
    IpcBarrierError, IpcBarrierParams, IpcClearanceState, PatternKind, SimError,
    SimulationArenaBudget, clamp_denier, clamp_garter_strain_bps, clamp_garter_stretch_bps,
    clamp_ipc_dhat_um, compute_ipc_barrier_energy_bps, compute_triangle_area_stretch,
    evaluate_denier_base_opacity_bps, evaluate_denier_opacity_with_grazing_bps,
    evaluate_fishnet_coverage, evaluate_garter_seam, evaluate_hosiery_transmittance,
    evaluate_ipc_clearance, validate_hosiery_shader, validate_ipc_barrier_params,
};

fn make_strand(support: HairSupportZone, node_count: usize, seg_len: f32) -> HairStrand {
    let nodes = (0..node_count)
        .map(|i| {
            let y = -(i as f32) * seg_len;
            let z = (i as f32) * 0.008;
            HairNode {
                pos: [0.0, y, z],
                prev_pos: [0.0, y, z],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            }
        })
        .collect();
    HairStrand {
        support,
        segment_length: seg_len,
        stretch_compliance: 1.0e-5,
        bend_compliance: 2.0e-4,
        nodes,
    }
}

fn make_panel(id: &str) -> GarmentPanel {
    let diag = (0.20_f32 * 0.20_f32 + 0.20_f32 * 0.20_f32).sqrt();
    GarmentPanel {
        id: id.to_string(),
        thickness: 0.002,
        rest_uv_area: 0.04,
        vertices: vec![
            ClothVertex {
                pos: [0.0, 0.0, 0.0],
                prev_pos: [0.0, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.20, 0.0, 0.0],
                prev_pos: [0.20, 0.0, 0.0],
                inv_mass: 0.0,
            },
            ClothVertex {
                pos: [0.0, -0.20, 0.0],
                prev_pos: [0.0, -0.20, 0.0],
                inv_mass: 1.0,
            },
            ClothVertex {
                pos: [0.20, -0.20, 0.0],
                prev_pos: [0.20, -0.20, 0.0],
                inv_mass: 1.0,
            },
        ],
        triangles: vec![[0, 2, 1], [1, 2, 3]],
        edges: vec![
            ClothEdgeConstraint {
                a: 0,
                b: 1,
                rest_length: 0.20,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 2,
                b: 3,
                rest_length: 0.20,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 0,
                b: 2,
                rest_length: 0.20,
                compliance: 1.0e-6,
            },
            ClothEdgeConstraint {
                a: 1,
                b: 3,
                rest_length: 0.20,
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
fn xpbd_substep_stability_invalid_inputs_and_deterministic_digest() {
    assert!((FIXED_DT - 1.0 / 120.0).abs() < 1.0e-7);

    // Substep sweep across all four hair support zones.
    let zones = [
        HairSupportZone::Head,
        HairSupportZone::Temple,
        HairSupportZone::Chest,
        HairSupportZone::Back,
    ];
    let run_pair = |substeps: usize| -> (String, String) {
        let mut hair = HairSolver::new(SimulationArenaBudget::default());
        for zone in zones {
            hair.add_strand(make_strand(zone, 6, 0.04)).unwrap();
        }
        let mut cloth = ClothSolver::new(SimulationArenaBudget::default());
        cloth.substeps = substeps;
        cloth.add_panel(make_panel("pleat_a")).unwrap();
        cloth.add_panel(make_panel("pleat_b")).unwrap();

        let capsules = [BodyCapsule {
            center_a: [-0.25, -0.14, 0.05],
            center_b: [0.35, -0.14, 0.05],
            radius: 0.06,
        }];
        for _ in 0..32 {
            hair.step([0.0, -9.81, 0.4], &capsules, substeps).unwrap();
            cloth.step([0.0, -9.81, 0.4], &capsules).unwrap();
        }

        for strand in &hair.strands {
            assert_eq!(strand.nodes[0].pos, [0.0, 0.0, 0.0]);
            for pair in strand.nodes.windows(2) {
                let dx = pair[1].pos[0] - pair[0].pos[0];
                let dy = pair[1].pos[1] - pair[0].pos[1];
                let dz = pair[1].pos[2] - pair[0].pos[2];
                let seg = (dx * dx + dy * dy + dz * dz).sqrt();
                assert!(seg.is_finite() && seg < 0.25);
            }
            for node in &strand.nodes {
                assert!(node.pos.iter().all(|c| c.is_finite()));
                let q = node.orientation_quat;
                let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                assert!((norm - 1.0).abs() < 1.0e-4);
            }
        }
        for panel in &cloth.panels {
            assert_eq!(panel.vertices[0].pos, [0.0, 0.0, 0.0]);
            assert_eq!(panel.vertices[1].pos, [0.20, 0.0, 0.0]);
            for v in &panel.vertices {
                assert!(v.pos.iter().all(|c| c.is_finite()));
            }
        }

        let hair_json = serde_json::to_string(&hair).unwrap();
        let cloth_json = serde_json::to_string(&cloth).unwrap();
        let hair_rt: HairSolver = serde_json::from_str(&hair_json).unwrap();
        let cloth_rt: ClothSolver = serde_json::from_str(&cloth_json).unwrap();
        assert_eq!(hair_rt, hair);
        assert_eq!(cloth_rt, cloth);
        (hair_json, cloth_json)
    };

    for substeps in [1, 2, 4, 8] {
        let (h1, c1) = run_pair(substeps);
        let (h2, c2) = run_pair(substeps);
        assert_eq!(h1, h2);
        assert_eq!(c1, c2);
        assert!(h1.is_ascii() && c1.is_ascii());
    }

    // Fail-closed validation of malformed solver inputs.
    let mut hair = HairSolver::new(SimulationArenaBudget::default());
    hair.add_strand(make_strand(HairSupportZone::Head, 3, 0.05))
        .unwrap();
    assert!(matches!(
        hair.step([0.0, -9.81, 0.0], &[], 0),
        Err(SimError::InvalidInput(_))
    ));
    assert!(matches!(
        hair.step([f32::NAN, -9.81, 0.0], &[], 2),
        Err(SimError::InvalidInput(_))
    ));
    let bad_radius = BodyCapsule {
        center_a: [0.0, 0.0, 0.0],
        center_b: [0.0, 0.1, 0.0],
        radius: -0.01,
    };
    assert!(matches!(
        hair.step([0.0, -9.81, 0.0], &[bad_radius], 2),
        Err(SimError::InvalidInput(_))
    ));
    let bad_center = BodyCapsule {
        center_a: [f32::INFINITY, 0.0, 0.0],
        center_b: [0.0, 0.1, 0.0],
        radius: 0.05,
    };
    assert!(matches!(
        hair.step([0.0, -9.81, 0.0], &[bad_center], 2),
        Err(SimError::InvalidInput(_))
    ));

    let mut bad_strand = make_strand(HairSupportZone::Temple, 2, 0.0);
    assert!(matches!(
        hair.add_strand(bad_strand.clone()),
        Err(SimError::InvalidInput(_))
    ));
    bad_strand.segment_length = 0.05;
    bad_strand.bend_compliance = -1.0;
    assert!(matches!(
        hair.add_strand(bad_strand.clone()),
        Err(SimError::InvalidInput(_))
    ));
    bad_strand.bend_compliance = 0.0;
    bad_strand.nodes[0].orientation_quat = [f32::NAN, 0.0, 0.0, 1.0];
    assert!(matches!(
        hair.add_strand(bad_strand),
        Err(SimError::InvalidInput(_))
    ));

    let mut cloth = ClothSolver::new(SimulationArenaBudget::default());
    cloth.substeps = 0;
    assert!(matches!(
        cloth.step([0.0, -9.81, 0.0], &[]),
        Err(SimError::InvalidInput(_))
    ));
    cloth.substeps = 2;
    assert!(matches!(
        cloth.step([0.0, f32::NEG_INFINITY, 0.0], &[]),
        Err(SimError::InvalidInput(_))
    ));

    let mut bad_panel = make_panel("bad");
    bad_panel.thickness = -0.01;
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
    let mut bad_panel = make_panel("bad_area");
    bad_panel.rest_uv_area = 0.0;
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
    let mut bad_panel = make_panel("bad_tri");
    bad_panel.triangles[0] = [0, 1, 99];
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
    let mut bad_panel = make_panel("bad_self_edge");
    bad_panel.edges[0].b = bad_panel.edges[0].a;
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
    let mut bad_panel = make_panel("bad_rest_len");
    bad_panel.edges[0].rest_length = 0.0;
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));
    let mut bad_panel = make_panel("bad_compliance");
    bad_panel.edges[0].compliance = -0.5;
    assert!(matches!(
        cloth.add_panel(bad_panel),
        Err(SimError::InvalidInput(_))
    ));

    // Arena budget enforcement on panel and constraint caps.
    let panel_cap = SimulationArenaBudget {
        max_hair_nodes: 64,
        max_cloth_vertices: 64,
        max_constraints: 32,
        max_panels: 1,
    };
    let mut cloth_limited = ClothSolver::new(panel_cap);
    cloth_limited.add_panel(make_panel("first")).unwrap();
    assert_eq!(
        cloth_limited.add_panel(make_panel("second")),
        Err(SimError::BudgetExceeded {
            resource: "panels",
            requested: 2,
            limit: 1,
        })
    );
    let constraint_cap = SimulationArenaBudget {
        max_hair_nodes: 64,
        max_cloth_vertices: 64,
        max_constraints: 4,
        max_panels: 4,
    };
    let mut hair_limited = HairSolver::new(constraint_cap);
    assert_eq!(
        hair_limited.add_strand(make_strand(HairSupportZone::Back, 5, 0.05)),
        Err(SimError::BudgetExceeded {
            resource: "constraints",
            requested: 7,
            limit: 4,
        })
    );
    let mut cloth_c_limited = ClothSolver::new(constraint_cap);
    assert_eq!(
        cloth_c_limited.add_panel(make_panel("over_edges")),
        Err(SimError::BudgetExceeded {
            resource: "constraints",
            requested: 6,
            limit: 4,
        })
    );
}

#[test]
fn capsule_sdf_degenerate_non_finite_and_area_stretch_guards() {
    let segment = BodyCapsule {
        center_a: [0.0, 0.0, 0.0],
        center_b: [0.0, 0.5, 0.0],
        radius: 0.1,
    };
    let on_axis = segment.project_point([0.0, 0.25, 0.0], 0.02);
    assert!(on_axis.iter().all(|c| c.is_finite()));
    assert!((segment.signed_distance(on_axis) - 0.02).abs() < 1.0e-5);

    for bad_input in [
        [f32::NAN, 0.2, 0.0],
        [0.0, f32::INFINITY, 0.0],
        [f32::NEG_INFINITY, f32::NAN, 0.0],
    ] {
        let recovered = segment.project_point(bad_input, 0.01);
        assert!(recovered.iter().all(|c| c.is_finite()));
        assert!(
            (segment.signed_distance(recovered) - 0.01).abs() < 1.0e-5,
            "expected non-finite input to project outside vertical capsule with margin"
        );
    }

    let horizontal = BodyCapsule {
        center_a: [0.0, 0.0, 0.0],
        center_b: [0.5, 0.0, 0.0],
        radius: 0.1,
    };
    let h_recovered = horizontal.project_point([f32::NAN, 0.0, 0.0], 0.02);
    assert!(h_recovered.iter().all(|c| c.is_finite()));
    assert!((horizontal.signed_distance(h_recovered) - 0.02).abs() < 1.0e-5);

    let neg_margin = segment.project_point([0.0, 0.25, 0.01], -5.0);
    assert!(segment.signed_distance(neg_margin) >= -1.0e-5);

    let sphere = BodyCapsule {
        center_a: [1.0, -1.0, 2.0],
        center_b: [1.0, -1.0, 2.0],
        radius: 0.25,
    };
    let pushed = sphere.project_point([1.0, -1.0, 2.0], 0.05);
    assert!(pushed.iter().all(|c| c.is_finite()));
    assert!((sphere.signed_distance(pushed) - 0.05).abs() < 1.0e-5);
    let sphere_nan = sphere.project_point([f32::NAN, -1.0, 2.0], 0.05);
    assert!(sphere_nan.iter().all(|c| c.is_finite()));
    assert!((sphere.signed_distance(sphere_nan) - 0.05).abs() < 1.0e-5);

    // Multi-capsule solver contact projection keeps movable vertices clear.
    let capsules = [
        BodyCapsule {
            center_a: [-0.2, -0.1, 0.01],
            center_b: [0.4, -0.1, 0.01],
            radius: 0.04,
        },
        BodyCapsule {
            center_a: [-0.2, -0.2, -0.02],
            center_b: [0.4, -0.2, -0.02],
            radius: 0.04,
        },
    ];
    let mut cloth = ClothSolver::new(SimulationArenaBudget::default());
    cloth.add_panel(make_panel("layered")).unwrap();
    for _ in 0..20 {
        cloth.step([0.0, -9.81, 0.0], &capsules).unwrap();
    }
    for v in &cloth.panels[0].vertices {
        assert!(v.pos.iter().all(|c| c.is_finite()));
        if v.inv_mass > 0.0 {
            assert!(capsules[1].signed_distance(v.pos) >= -1.0e-4);
        }
    }

    // Area stretch guards against NaN, zero/negative rest area, and extreme coordinates.
    assert_eq!(
        compute_triangle_area_stretch([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.5),
        1.0
    );
    assert_eq!(
        compute_triangle_area_stretch([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.0),
        1.0
    );
    assert_eq!(
        compute_triangle_area_stretch([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], -2.0),
        1.0
    );
    let huge =
        compute_triangle_area_stretch([0.0, 0.0, 0.0], [1.0e30, 0.0, 0.0], [0.0, 1.0e30, 0.0], 1.0);
    assert!(huge.is_finite() && huge > 0.0);
    let collinear =
        compute_triangle_area_stretch([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], 0.5);
    assert!(collinear.is_finite() && collinear > 0.0);
}

#[test]
fn ipc_barrier_extremes_boundary_transitions_and_serde() {
    assert_eq!(HOSIERY_IPC_KANI_HARNESS_COUNT, 2);

    assert_eq!(clamp_ipc_dhat_um(0), IPC_MIN_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(IPC_MIN_DHAT_UM - 1), IPC_MIN_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(IPC_MIN_DHAT_UM), IPC_MIN_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(IPC_MAX_DHAT_UM), IPC_MAX_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(IPC_MAX_DHAT_UM + 1), IPC_MAX_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(u32::MAX), IPC_MAX_DHAT_UM);

    let min_ok = IpcBarrierParams {
        d_hat_um: IPC_MIN_DHAT_UM,
        thickness_offset_um: 0,
    };
    let max_ok = IpcBarrierParams {
        d_hat_um: IPC_MAX_DHAT_UM,
        thickness_offset_um: IPC_MAX_OFFSET_UM,
    };
    assert_eq!(validate_ipc_barrier_params(min_ok), Ok(()));
    assert_eq!(validate_ipc_barrier_params(max_ok), Ok(()));

    let bad_dhat = IpcBarrierError::InvalidDhat { value: 1 };
    let bad_offset = IpcBarrierError::InvalidOffset {
        value: IPC_MAX_OFFSET_UM + 1,
    };
    assert!(bad_dhat.to_string().is_ascii());
    assert!(bad_offset.to_string().is_ascii());

    // Exact boundary transitions around thickness_offset_um and d_hat_um.
    let params = IpcBarrierParams {
        d_hat_um: 1_000,
        thickness_offset_um: 250,
    };
    assert_eq!(
        evaluate_ipc_clearance(i64::MIN, params),
        IpcClearanceState::ContactBlocked
    );
    assert_eq!(
        compute_ipc_barrier_energy_bps(i64::MIN, params),
        IPC_MAX_BARRIER_ENERGY_BPS
    );
    assert_eq!(
        evaluate_ipc_clearance(250, params),
        IpcClearanceState::ContactBlocked
    );
    assert_eq!(
        compute_ipc_barrier_energy_bps(250, params),
        IPC_MAX_BARRIER_ENERGY_BPS
    );
    assert_eq!(
        evaluate_ipc_clearance(251, params),
        IpcClearanceState::WithinBarrierActive
    );
    let near_energy = compute_ipc_barrier_energy_bps(251, params);
    assert!(near_energy > 0 && near_energy < IPC_MAX_BARRIER_ENERGY_BPS);
    assert_eq!(
        evaluate_ipc_clearance(1_249, params),
        IpcClearanceState::WithinBarrierActive
    );
    assert_eq!(
        evaluate_ipc_clearance(1_250, params),
        IpcClearanceState::SafeClear
    );
    assert_eq!(compute_ipc_barrier_energy_bps(1_250, params), 0);
    assert_eq!(
        evaluate_ipc_clearance(i64::MAX, params),
        IpcClearanceState::SafeClear
    );
    assert_eq!(compute_ipc_barrier_energy_bps(i64::MAX, params), 0);

    // Non-increasing energy sweep across the barrier shell.
    let mut prev = IPC_MAX_BARRIER_ENERGY_BPS;
    for d in (250..=1_300).step_by(25) {
        let e = compute_ipc_barrier_energy_bps(d, params);
        assert!(e <= prev);
        assert!(e <= IPC_MAX_BARRIER_ENERGY_BPS);
        prev = e;
    }

    // Raw out-of-bounds d_hat_um clamps internally without overflow or panic.
    let clamped_raw = IpcBarrierParams {
        d_hat_um: u32::MAX,
        thickness_offset_um: u32::MAX,
    };
    let e_clamped = compute_ipc_barrier_energy_bps(0, clamped_raw);
    assert_eq!(e_clamped, IPC_MAX_BARRIER_ENERGY_BPS);
    assert_eq!(
        evaluate_ipc_clearance(0, clamped_raw),
        IpcClearanceState::ContactBlocked
    );

    let encoded_params = serde_json::to_string(&params).unwrap();
    let decoded_params: IpcBarrierParams = serde_json::from_str(&encoded_params).unwrap();
    assert_eq!(decoded_params, params);
    let encoded_state = serde_json::to_string(&IpcClearanceState::WithinBarrierActive).unwrap();
    assert_eq!(encoded_state, "\"within_barrier_active\"");
    let decoded_state: IpcClearanceState = serde_json::from_str(&encoded_state).unwrap();
    assert_eq!(decoded_state, IpcClearanceState::WithinBarrierActive);
}

#[test]
fn garter_seam_coupling_and_hosiery_optical_invariants() {
    assert_eq!(clamp_garter_strain_bps(0), 0);
    assert_eq!(
        clamp_garter_strain_bps(GARTER_MAX_STRAIN_BPS),
        GARTER_MAX_STRAIN_BPS
    );
    assert_eq!(
        clamp_garter_strain_bps(GARTER_MAX_STRAIN_BPS + 5),
        GARTER_MAX_STRAIN_BPS
    );
    assert_eq!(clamp_garter_strain_bps(u32::MAX), GARTER_MAX_STRAIN_BPS);

    assert_eq!(clamp_garter_stretch_bps(0), 0);
    assert_eq!(
        clamp_garter_stretch_bps(GARTER_MAX_STRETCH_BPS),
        GARTER_MAX_STRETCH_BPS
    );
    assert_eq!(
        clamp_garter_stretch_bps(GARTER_MAX_STRETCH_BPS + 5),
        GARTER_MAX_STRETCH_BPS
    );
    assert_eq!(clamp_garter_stretch_bps(u32::MAX), GARTER_MAX_STRETCH_BPS);

    // Monotonic skindentation and edge bulge in both tension and compliance.
    let mut prev_indent = 0;
    let mut prev_bulge = 0;
    for tension in (0..=12_000).step_by(2_000) {
        let eval = evaluate_garter_seam(tension, 15_000, 7_500);
        assert!(eval.clamped_strain_bps <= GARTER_MAX_STRAIN_BPS);
        assert!(eval.clamped_stretch_bps == 15_000);
        assert!(eval.skindentation_um >= prev_indent);
        assert!(eval.edge_bulge_um >= prev_bulge);
        assert!(eval.skindentation_um <= GARTER_MAX_SKINDENT_UM);
        assert!(eval.edge_bulge_um <= GARTER_MAX_EDGE_BULGE_UM);
        prev_indent = eval.skindentation_um;
        prev_bulge = eval.edge_bulge_um;
    }

    let mut prev_comp_indent = 0;
    for comp in (0..=10_000).step_by(2_500) {
        let eval = evaluate_garter_seam(8_000, u32::MAX, comp);
        assert_eq!(eval.clamped_stretch_bps, GARTER_MAX_STRETCH_BPS);
        assert!(eval.skindentation_um >= prev_comp_indent);
        prev_comp_indent = eval.skindentation_um;
    }

    let encoded_eval = serde_json::to_string(&evaluate_garter_seam(6_000, 12_000, 5_000)).unwrap();
    let decoded_eval: GarterSeamEval = serde_json::from_str(&encoded_eval).unwrap();
    assert_eq!(decoded_eval, evaluate_garter_seam(6_000, 12_000, 5_000));

    // Denier clamping and out-of-range ndotv_bps clamping.
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(DENIER_MIN - 1), DENIER_MIN);
    assert_eq!(clamp_denier(DENIER_MAX + 1), DENIER_MAX);
    assert_eq!(clamp_denier(u16::MAX), DENIER_MAX);
    for d in [DENIER_MIN, 40, 80, DENIER_MAX] {
        let base = evaluate_denier_base_opacity_bps(d);
        assert_eq!(evaluate_denier_opacity_with_grazing_bps(d, u16::MAX), base);
        let grazing = evaluate_denier_opacity_with_grazing_bps(d, 0);
        assert!(grazing >= base && grazing <= HOSIERY_BPS_MAX);
    }

    // All 7 hosiery presets remain bounded under degenerate/non-finite optical inputs.
    validate_hosiery_shader().unwrap();
    let build_digest_payload = || -> String {
        let entries: Vec<_> = HosieryPreset::ALL
            .iter()
            .map(|preset| {
                let p = preset.optical_params();
                let bad_t = evaluate_hosiery_transmittance(f32::NAN, f32::NEG_INFINITY, &p);
                assert!(bad_t.optical_path_length.is_finite());
                assert!((0.0..=1.0).contains(&bad_t.transmittance));
                assert!((0.0..=1.0).contains(&bad_t.opacity));
                assert!((bad_t.transmittance + bad_t.opacity - 1.0).abs() < 1.0e-6);
                assert!((0.0..=1.0).contains(&bad_t.anisotropic_sheen));

                let bad_f =
                    evaluate_fishnet_coverage([f32::NAN, f32::INFINITY], [0.0, f32::NAN], -1.0, &p);
                assert!((0.0..=1.0).contains(&bad_f.coverage));
                assert!((0.0..=1.0).contains(&bad_f.knot_bulge_normal_offset));
                assert!((0.0..=1.0).contains(&bad_f.ambient_occlusion));
                if p.pattern == PatternKind::SolidWeave {
                    assert_eq!(bad_f.coverage, 1.0);
                    assert_eq!(bad_f.knot_bulge_normal_offset, 0.0);
                }
                (preset.optical_params(), bad_t, bad_f)
            })
            .collect();
        serde_json::to_string(&entries).unwrap()
    };

    let d1 = build_digest_payload();
    let d2 = build_digest_payload();
    assert_eq!(d1, d2);
    assert!(d1.is_ascii());
}
