#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothEdgeConstraint, ClothSolver, ClothVertex, FIXED_DT, GarmentPanel,
    HOSIERY_WGSL_SHADER, HairNode, HairSolver, HairStrand, HairSupportZone, HosieryOpticalParams,
    HosieryPreset, PatternKind, SimError, SimulationArenaBudget, compute_triangle_area_stretch,
    evaluate_fishnet_coverage, evaluate_hosiery_transmittance, validate_hosiery_shader,
};

fn build_vertical_strand(node_count: usize, seg_len: f32) -> HairStrand {
    let nodes = (0..node_count)
        .map(|i| {
            let y = -(i as f32) * seg_len;
            HairNode {
                pos: [0.0, y, 0.0],
                prev_pos: [0.0, y, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            }
        })
        .collect();
    HairStrand {
        support: HairSupportZone::Head,
        segment_length: seg_len,
        stretch_compliance: 1.0e-5,
        bend_compliance: 2.0e-4,
        nodes,
    }
}

fn build_cloth_quad_panel() -> GarmentPanel {
    let vertices = vec![
        ClothVertex {
            pos: [0.0, 0.0, 0.0],
            prev_pos: [0.0, 0.0, 0.0],
            inv_mass: 0.0,
        },
        ClothVertex {
            pos: [0.25, 0.0, 0.0],
            prev_pos: [0.25, 0.0, 0.0],
            inv_mass: 0.0,
        },
        ClothVertex {
            pos: [0.0, -0.25, 0.0],
            prev_pos: [0.0, -0.25, 0.0],
            inv_mass: 1.0,
        },
        ClothVertex {
            pos: [0.25, -0.25, 0.0],
            prev_pos: [0.25, -0.25, 0.0],
            inv_mass: 1.0,
        },
    ];
    let diag = (0.25_f32 * 0.25_f32 + 0.25_f32 * 0.25_f32).sqrt();
    let edges = vec![
        ClothEdgeConstraint {
            a: 0,
            b: 1,
            rest_length: 0.25,
            compliance: 1.0e-6,
        },
        ClothEdgeConstraint {
            a: 2,
            b: 3,
            rest_length: 0.25,
            compliance: 1.0e-6,
        },
        ClothEdgeConstraint {
            a: 0,
            b: 2,
            rest_length: 0.25,
            compliance: 1.0e-6,
        },
        ClothEdgeConstraint {
            a: 1,
            b: 3,
            rest_length: 0.25,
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
    ];
    GarmentPanel {
        id: "skirt_front".to_string(),
        thickness: 0.002,
        rest_uv_area: 0.25 * 0.25,
        vertices,
        triangles: vec![[0, 2, 1], [1, 2, 3]],
        edges,
    }
}

#[test]
fn hair_solver_240_step_cosserat_stability_and_capsule_projection() {
    let mut solver = HairSolver::new(SimulationArenaBudget::default());
    let mut strand = build_vertical_strand(10, 0.05);
    // Offset slightly horizontally so gravity swings strand directly against the capsule.
    for (i, node) in strand.nodes.iter_mut().enumerate() {
        node.pos[2] = (i as f32) * 0.012;
        node.prev_pos[2] = node.pos[2];
    }
    solver.add_strand(strand).unwrap();

    let capsules = [BodyCapsule {
        center_a: [-0.2, -0.22, 0.06],
        center_b: [0.2, -0.22, 0.06],
        radius: 0.08,
    }];

    for _ in 0..240 {
        solver.step([0.0, -9.81, 0.0], &capsules, 4).unwrap();
    }

    assert!((FIXED_DT - 1.0 / 120.0).abs() < 1.0e-7);
    let root = solver.strands[0].nodes[0];
    assert_eq!(root.pos, [0.0, 0.0, 0.0]);

    for node in &solver.strands[0].nodes {
        assert!(node.pos.iter().all(|c| c.is_finite()));
        assert!(node.prev_pos.iter().all(|c| c.is_finite()));
        let q = node.orientation_quat;
        assert!(q.iter().all(|c| c.is_finite()));
        let q_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!(
            (q_len - 1.0).abs() < 1.0e-4,
            "expected unit quaternion, got norm {q_len}"
        );
        if node.inv_mass > 0.0 {
            let sd = capsules[0].signed_distance(node.pos);
            assert!(sd >= -1.0e-4, "movable hair node penetrated capsule: {sd}");
        }
    }
}

#[test]
fn cloth_solver_120hz_stability_and_pinned_invariance() {
    let mut solver = ClothSolver::new(SimulationArenaBudget::default());
    solver.add_panel(build_cloth_quad_panel()).unwrap();
    let initial_pin_0 = solver.panels[0].vertices[0].pos;
    let initial_pin_1 = solver.panels[0].vertices[1].pos;

    let capsule = BodyCapsule {
        center_a: [-0.2, -0.2, 0.02],
        center_b: [0.4, -0.2, 0.02],
        radius: 0.05,
    };

    for _ in 0..120 {
        solver.step([0.0, -9.81, 0.6], &[capsule]).unwrap();
    }

    assert_eq!(solver.panels[0].vertices[0].pos, initial_pin_0);
    assert_eq!(solver.panels[0].vertices[1].pos, initial_pin_1);

    for v in &solver.panels[0].vertices {
        assert!(v.pos.iter().all(|c| c.is_finite()));
        if v.inv_mass > 0.0 {
            let sd = capsule.signed_distance(v.pos);
            assert!(sd >= -1.0e-4, "cloth vertex penetrated capsule: {sd}");
        }
    }
}

#[test]
fn triangle_area_stretch_exact_ratio_and_clamping() {
    let v0 = [0.0, 0.0, 0.0];
    let v1 = [2.0, 0.0, 0.0];
    let v2 = [0.0, 2.0, 0.0];
    // Original right triangle with side 1 has area 0.5; doubled side has area 2.0 -> ratio 4.0.
    let stretch = compute_triangle_area_stretch(v0, v1, v2, 0.5);
    assert!(
        (stretch - 4.0).abs() < 1.0e-6,
        "expected 4.0, got {stretch}"
    );

    let degenerate = compute_triangle_area_stretch(v0, v0, v0, 0.5);
    assert!(degenerate.is_finite() && degenerate > 0.0);
}

#[test]
fn beer_lambert_monotonicity_across_stretch_and_grazing() {
    let params = HosieryPreset::Denier15SheerSilk.optical_params();

    let stretches = [1.0_f32, 1.25, 1.5, 2.0];
    let mut prev_t = -1.0_f32;
    for s in stretches {
        let sample = evaluate_hosiery_transmittance(0.75, s, &params);
        assert!(sample.optical_path_length.is_finite());
        assert!((0.0..=1.0).contains(&sample.transmittance));
        assert!((0.0..=1.0).contains(&sample.opacity));
        assert!((sample.transmittance + sample.opacity - 1.0).abs() < 1.0e-6);
        assert!(
            sample.transmittance > prev_t,
            "transmittance must strictly increase with stretch"
        );
        prev_t = sample.transmittance;
    }

    let cosines = [0.1_f32, 0.3, 0.6, 1.0];
    let mut prev_cos_t = -1.0_f32;
    for c in cosines {
        let sample = evaluate_hosiery_transmittance(c, 1.2, &params);
        assert!(sample.transmittance.is_finite());
        assert!((0.0..=1.0).contains(&sample.transmittance));
        assert!(
            sample.transmittance > prev_cos_t,
            "transmittance must strictly increase as cos_theta_v increases"
        );
        prev_cos_t = sample.transmittance;
    }
}

#[test]
fn all_seven_presets_produce_distinct_profiles_and_denier_ordering() {
    let mut profiles = Vec::new();
    for preset in HosieryPreset::ALL {
        profiles.push(preset.optical_params());
    }
    assert_eq!(profiles.len(), 7);

    for i in 0..profiles.len() {
        for j in (i + 1)..profiles.len() {
            assert_ne!(
                profiles[i], profiles[j],
                "presets {i} and {j} must be distinct"
            );
        }
    }

    let d5 = evaluate_hosiery_transmittance(
        0.8,
        1.1,
        &HosieryPreset::Denier5UltraSheer.optical_params(),
    );
    let d15 = evaluate_hosiery_transmittance(
        0.8,
        1.1,
        &HosieryPreset::Denier15SheerSilk.optical_params(),
    );
    let d40 = evaluate_hosiery_transmittance(
        0.8,
        1.1,
        &HosieryPreset::Denier40SemiOpaque.optical_params(),
    );
    let d80 = evaluate_hosiery_transmittance(
        0.8,
        1.1,
        &HosieryPreset::Denier80MatteTights.optical_params(),
    );
    assert!(d5.transmittance > d15.transmittance);
    assert!(d15.transmittance > d40.transmittance);
    assert!(d40.transmittance > d80.transmittance);
}

#[test]
fn fishnet_coverage_bounds_knot_bulge_and_antialiasing() {
    let diamond = HosieryPreset::FishnetWide.optical_params();
    let hex = HosieryOpticalParams {
        pattern: PatternKind::FishnetHex,
        ..diamond.clone()
    };

    let knot = evaluate_fishnet_coverage([0.0, 0.0], [1.0, 1.0], 0.1, &diamond);
    let hole = evaluate_fishnet_coverage(
        [
            0.0,
            0.5 * diamond.lattice_pitch_mm * std::f32::consts::SQRT_2,
        ],
        [1.0, 1.0],
        0.1,
        &diamond,
    );

    assert!((0.0..=1.0).contains(&knot.coverage));
    assert!((0.0..=1.0).contains(&hole.coverage));
    assert!(knot.coverage > hole.coverage);
    assert!(knot.knot_bulge_normal_offset > hole.knot_bulge_normal_offset);

    // Wide filter width suppresses high-frequency contrast (zero Moire).
    let wide_knot = evaluate_fishnet_coverage([0.0, 0.0], [1.0, 1.0], 20.0, &diamond);
    let wide_hole = evaluate_fishnet_coverage(
        [
            0.0,
            0.5 * diamond.lattice_pitch_mm * std::f32::consts::SQRT_2,
        ],
        [1.0, 1.0],
        20.0,
        &diamond,
    );
    let narrow_contrast = (knot.coverage - hole.coverage).abs();
    let wide_contrast = (wide_knot.coverage - wide_hole.coverage).abs();
    assert!(wide_contrast < narrow_contrast * 0.25);

    let hex_sample = evaluate_fishnet_coverage([1.2, 2.3], [1.1, 1.0], 0.2, &hex);
    assert!((0.0..=1.0).contains(&hex_sample.coverage));
    assert!((0.0..=1.0).contains(&hex_sample.ambient_occlusion));
}

#[test]
fn arena_budget_fails_closed_on_hard_caps() {
    let tight = SimulationArenaBudget {
        max_hair_nodes: 4,
        max_cloth_vertices: 3,
        max_constraints: 4,
        max_panels: 1,
    };

    assert_eq!(
        tight.validate_hair_nodes(5),
        Err(SimError::BudgetExceeded {
            resource: "hair_nodes",
            requested: 5,
            limit: 4,
        })
    );
    assert_eq!(
        tight.validate_cloth_vertices(4),
        Err(SimError::BudgetExceeded {
            resource: "cloth_vertices",
            requested: 4,
            limit: 3,
        })
    );
    assert_eq!(
        tight.validate_constraints(5),
        Err(SimError::BudgetExceeded {
            resource: "constraints",
            requested: 5,
            limit: 4,
        })
    );
    assert_eq!(
        tight.validate_panels(2),
        Err(SimError::BudgetExceeded {
            resource: "panels",
            requested: 2,
            limit: 1,
        })
    );

    let mut hair = HairSolver::new(tight);
    assert!(matches!(
        hair.add_strand(build_vertical_strand(6, 0.05)),
        Err(SimError::BudgetExceeded {
            resource: "hair_nodes",
            ..
        })
    ));

    let mut cloth = ClothSolver::new(tight);
    assert!(matches!(
        cloth.add_panel(build_cloth_quad_panel()),
        Err(SimError::BudgetExceeded {
            resource: "cloth_vertices",
            ..
        })
    ));
}

#[test]
fn embedded_wgsl_shader_passes_validation() {
    validate_hosiery_shader().unwrap();
    assert!(HOSIERY_WGSL_SHADER.contains("@vertex"));
    assert!(HOSIERY_WGSL_SHADER.contains("@fragment"));
    assert!(HOSIERY_WGSL_SHADER.contains("fwidth("));
}

#[test]
fn serde_json_round_trip_params_and_hair_strand() {
    let params = HosieryPreset::LaceGarterTrim.optical_params();
    let encoded_params = serde_json::to_string(&params).unwrap();
    let decoded_params: HosieryOpticalParams = serde_json::from_str(&encoded_params).unwrap();
    assert_eq!(params, decoded_params);

    let strand = build_vertical_strand(5, 0.04);
    let encoded_strand = serde_json::to_string(&strand).unwrap();
    let decoded_strand: HairStrand = serde_json::from_str(&encoded_strand).unwrap();
    assert_eq!(strand, decoded_strand);
}

#[test]
fn hosiery_wgsl_labels_and_errors_are_ascii_safe() {
    assert!(HOSIERY_WGSL_SHADER.is_ascii());
    validate_hosiery_shader().unwrap();
    for token in [
        "fwidth(",
        "exp(",
        "smoothstep(",
        "evaluate_diamond_fishnet",
        "knot_bulge_strength",
        "extinction_sigma",
        "rest_thickness",
    ] {
        assert!(
            HOSIERY_WGSL_SHADER.contains(token),
            "missing hosiery WGSL invariant token: {token}"
        );
    }

    let errors = [
        SimError::BudgetExceeded {
            resource: "hair_nodes",
            requested: 10,
            limit: 4,
        },
        SimError::InvalidInput("panel rest_uv_area must be finite and positive"),
    ];
    for err in errors {
        let msg = err.to_string();
        assert!(msg.is_ascii(), "non-ASCII SimError message: {msg}");
    }
}

#[test]
fn hosiery_and_solver_snapshots_are_deterministic_and_ascii_safe() {
    let build_hosiery_snapshot = || -> String {
        let entries: Vec<_> = HosieryPreset::ALL
            .iter()
            .map(|preset| {
                let params = preset.optical_params();
                let trans = evaluate_hosiery_transmittance(0.72, 1.15, &params);
                let fish = evaluate_fishnet_coverage([1.5, 2.25], [1.1, 1.05], 0.15, &params);
                assert!((0.0..=1.0).contains(&trans.transmittance));
                assert!((trans.transmittance + trans.opacity - 1.0).abs() < 1.0e-6);
                assert!((0.0..=1.0).contains(&fish.coverage));
                assert!((0.0..=1.0).contains(&fish.knot_bulge_normal_offset));
                assert!((0.0..=1.0).contains(&fish.ambient_occlusion));
                if matches!(
                    params.pattern,
                    PatternKind::FishnetDiamond | PatternKind::FishnetHex | PatternKind::LaceTrim
                ) {
                    assert!(params.knot_bulge_strength > 0.0);
                    let hole = evaluate_fishnet_coverage(
                        [
                            0.0,
                            0.5 * params.lattice_pitch_mm * std::f32::consts::SQRT_2,
                        ],
                        [1.0, 1.0],
                        0.1,
                        &params,
                    );
                    let knot = evaluate_fishnet_coverage([0.0, 0.0], [1.0, 1.0], 0.1, &params);
                    assert!(knot.coverage >= hole.coverage);
                    assert!(knot.knot_bulge_normal_offset > 0.0);
                } else {
                    assert!((fish.coverage - 1.0).abs() < 1.0e-6);
                    assert_eq!(fish.knot_bulge_normal_offset, 0.0);
                }
                (params, trans, fish)
            })
            .collect();
        serde_json::to_string(&entries).expect("serialize hosiery snapshot")
    };

    let hosiery_a = build_hosiery_snapshot();
    let hosiery_b = build_hosiery_snapshot();
    assert_eq!(hosiery_a, hosiery_b);
    assert!(hosiery_a.is_ascii());

    let run_solvers = || -> (String, String) {
        let mut hair = HairSolver::new(SimulationArenaBudget::default());
        hair.add_strand(build_vertical_strand(6, 0.05)).unwrap();
        let mut cloth = ClothSolver::new(SimulationArenaBudget::default());
        cloth.add_panel(build_cloth_quad_panel()).unwrap();
        let capsule = BodyCapsule {
            center_a: [-0.2, -0.2, 0.04],
            center_b: [0.3, -0.2, 0.04],
            radius: 0.05,
        };
        for _ in 0..24 {
            hair.step([0.0, -9.81, 0.3], &[capsule], 4).unwrap();
            cloth.step([0.0, -9.81, 0.3], &[capsule]).unwrap();
        }
        (
            serde_json::to_string(&hair).expect("serialize hair solver"),
            serde_json::to_string(&cloth).expect("serialize cloth solver"),
        )
    };

    let (hair_a, cloth_a) = run_solvers();
    let (hair_b, cloth_b) = run_solvers();
    assert_eq!(hair_a, hair_b);
    assert_eq!(cloth_a, cloth_b);
    assert!(hair_a.is_ascii());
    assert!(cloth_a.is_ascii());
}
