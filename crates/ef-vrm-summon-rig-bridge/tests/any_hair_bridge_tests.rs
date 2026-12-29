//! Integration tests for bridging `bevy-any-hair` grooms into
//! `ef-vrm-summon-rig-bridge`'s 120 Hz shoulder-drape hair-contact solver,
//! `avian-avbd-cloth`-compatible constraint descriptors, and PMX bone-chain
//! conversion helpers.

use bevy_any_hair::{
    AnyHairConfig, AnyHairGroom, HairFlowField, ScalpEllipsoid, ScalpProxy, SolidHairMesh,
    build_hair_groom,
};
use ef_hoyo_model_catalog::{
    AvianPhysicsBlueprint, BevyRigBlueprint, BoneBlueprint, CoordinateSpace, RigPhysicsExtraction,
    SemanticTag, SkeletonBlueprint, SkinnedMeshBlueprint, SphereMode, SubmeshSlot,
};
use ef_rig_anim::HumanoidSkeleton;
use ef_vrm_summon_rig_bridge::{
    AvbdHairDistanceKind, CLEARANCE_VERIFY_TOLERANCE_M, HairGroomBridgeConfig,
    HairGroomPhysicsBinding, MAX_ROOT_PIN_DRIFT_M, MAX_SPRING_BONE_CHAIN_NODES,
    MAX_TOTAL_SPRING_BONE_NODES, ROOT_PIN_BIND_U_EPS, default_shoulder_torso_triangles,
    pmx_blueprint_to_scalp_and_flow, validate_spring_bone_chain,
};

fn build_test_groom(flow: HairFlowField) -> AnyHairGroom {
    let scalp = ScalpProxy::uv_sphere(ScalpEllipsoid::default(), 10, 16);
    let config = AnyHairConfig::default();
    let solid = SolidHairMesh::synthetic_shell(&scalp, 0.025, config.guides.base_length);
    build_hair_groom(scalp, flow, Some(&solid), config).expect("build groom")
}

fn make_bone(
    index: usize,
    name: &str,
    parent: Option<usize>,
    bind_translation: [f32; 3],
    tags: Vec<SemanticTag>,
) -> BoneBlueprint {
    BoneBlueprint {
        index,
        name: name.to_owned(),
        name_en: name.to_owned(),
        parent,
        bind_translation,
        inverse_bindpose: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        tags,
    }
}

fn synthetic_pmx_hair_blueprint(twin_tails: bool) -> BevyRigBlueprint {
    let mut bones = vec![
        make_bone(
            0,
            "head",
            None,
            [0.0, 1.50, 0.0],
            vec![SemanticTag::StandardBody],
        ),
        make_bone(
            1,
            "chest",
            None,
            [0.0, 1.25, 0.0],
            vec![SemanticTag::StandardBody],
        ),
        make_bone(
            2,
            "HairFront_01",
            Some(0),
            [0.0, 1.55, 0.085],
            vec![SemanticTag::HairChain],
        ),
        make_bone(
            3,
            "HairFront_02",
            Some(2),
            [0.0, 1.44, 0.095],
            vec![SemanticTag::HairChain],
        ),
        make_bone(
            4,
            "HairSide_L",
            Some(0),
            [-0.085, 1.50, 0.04],
            vec![SemanticTag::HairChain],
        ),
        make_bone(
            5,
            "HairSide_R",
            Some(0),
            [0.085, 1.50, 0.04],
            vec![SemanticTag::HairChain],
        ),
    ];
    if twin_tails {
        bones.push(make_bone(
            6,
            "HairTail_L_01",
            Some(0),
            [-0.10, 1.52, -0.06],
            vec![SemanticTag::HairChain],
        ));
        bones.push(make_bone(
            7,
            "HairTail_L_02",
            Some(6),
            [-0.11, 1.24, -0.08],
            vec![SemanticTag::HairChain],
        ));
        bones.push(make_bone(
            8,
            "HairTail_R_01",
            Some(0),
            [0.10, 1.52, -0.06],
            vec![SemanticTag::HairChain],
        ));
        bones.push(make_bone(
            9,
            "HairTail_R_02",
            Some(8),
            [0.11, 1.24, -0.08],
            vec![SemanticTag::HairChain],
        ));
    } else {
        bones.push(make_bone(
            6,
            "HairBack_01",
            Some(0),
            [0.0, 1.51, -0.09],
            vec![SemanticTag::HairChain],
        ));
        bones.push(make_bone(
            7,
            "HairBack_02",
            Some(6),
            [0.0, 1.22, -0.10],
            vec![SemanticTag::HairChain],
        ));
    }

    BevyRigBlueprint {
        model_name: "TestHairModel".to_owned(),
        model_name_en: "TestHairModel".to_owned(),
        source_version: 2.0,
        coordinate_space: CoordinateSpace::BevyRightHanded,
        mesh: SkinnedMeshBlueprint {
            positions: vec![[0.0, 1.50, 0.08], [0.02, 1.48, 0.08], [0.0, 1.45, 0.08]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            additional_uvs: Vec::new(),
            indices: vec![0, 1, 2],
            joint_indices: vec![[2, 0, 0, 0]; 3],
            joint_weights: vec![[1.0, 0.0, 0.0, 0.0]; 3],
            sdef_params: Vec::new(),
            submeshes: vec![SubmeshSlot {
                material_index: 0,
                name: "Hair".to_owned(),
                name_en: "Hair".to_owned(),
                index_start: 0,
                index_count: 3,
                texture_path: None,
                sphere_texture_path: None,
                sphere_mode: SphereMode::Disabled,
                double_sided: true,
                alpha_cutout_hint: false,
                tags: vec![SemanticTag::HairChain],
            }],
        },
        skeleton: SkeletonBlueprint { bones },
        physics: AvianPhysicsBlueprint {
            colliders: Vec::new(),
            joints: Vec::new(),
        },
        extraction: RigPhysicsExtraction {
            materials: Vec::new(),
            bones: Vec::new(),
            rigid_bodies: Vec::new(),
            spring_chains: Vec::new(),
            collider_proxies: Vec::new(),
            garter_straps: Vec::new(),
            jiggle_groups: Vec::new(),
            skindentation_zones: Vec::new(),
            abyssal_void_materials: Vec::new(),
            face_stencil_materials: Vec::new(),
            eye_highlight_materials: Vec::new(),
        },
    }
}

#[test]
fn any_hair_center_part_binding_pins_roots_and_passes_120hz_sway() {
    let groom = build_test_groom(HairFlowField::center_part_layered());
    let binding = HairGroomPhysicsBinding::from_groom(&groom, HairGroomBridgeConfig::default())
        .expect("build binding");

    assert_eq!(binding.selected_guide_ids.len(), 32);
    assert_eq!(binding.pinned_root_count, groom.strands.master_guides.len());
    assert_eq!(binding.dynamic_tip_count, groom.strands.master_guides.len());
    assert!(!binding.strand_specs.is_empty());

    let avbd = &binding.avbd_constraints;
    assert_eq!(avbd.vertices.len(), avbd.vertex_bindings.len());
    assert!(!avbd.distances.is_empty());
    assert!(!avbd.bends.is_empty());
    assert!(!avbd.pins.is_empty());

    // Every root vertex (xpbd_bind_u == 0.0) must have a hard pin.
    for vb in &avbd.vertex_bindings {
        if vb.xpbd_bind_u <= ROOT_PIN_BIND_U_EPS {
            assert!(vb.is_root_pinned, "root vertex must be marked pinned");
            let has_hard_pin = avbd.pins.iter().any(|p| p.vertex == vb.vertex && p.hard);
            assert!(has_hard_pin, "root vertex {} missing hard pin", vb.vertex);
        } else if !vb.is_collar_anchor {
            assert!(
                !vb.is_root_pinned,
                "interior/tip vertex must not be hard-pinned"
            );
            let has_hard_pin = avbd.pins.iter().any(|p| p.vertex == vb.vertex && p.hard);
            assert!(
                !has_hard_pin,
                "dynamic vertex {} must not carry hard pin",
                vb.vertex
            );
        }
    }

    // All constraint indices must stay strictly in bounds.
    let v_count = avbd.vertices.len();
    for p in &avbd.pins {
        assert!(p.vertex < v_count);
    }
    for d in &avbd.distances {
        assert!(d.a < v_count && d.b < v_count);
        assert!(d.rest_length.is_finite() && d.rest_length >= 0.0);
        assert!(d.stiffness.is_finite() && d.stiffness > 0.0);
    }
    for b in &avbd.bends {
        assert!(b.prev < v_count && b.center < v_count && b.next < v_count);
        assert!(b.rest_angle_rad.is_finite());
    }

    // Verify 120-step simulated sway keeps roots pinned and moves tips dynamically.
    let torso = default_shoulder_torso_triangles();
    let report = binding.simulate_sway_120hz(&torso, 120, 0.35, 0.12);
    assert_eq!(report.steps_executed, 120);
    assert!(report.substeps_executed >= 118);
    assert!(report.all_finite);
    assert!(
        report.max_root_displacement_m <= MAX_ROOT_PIN_DRIFT_M,
        "root drift {} exceeded {}",
        report.max_root_displacement_m,
        MAX_ROOT_PIN_DRIFT_M
    );
    assert!(
        report.max_tip_displacement_m > 0.001,
        "expected dynamic tip motion, got {}",
        report.max_tip_displacement_m
    );
    assert!(
        report.min_head_clearance_m >= -CLEARANCE_VERIFY_TOLERANCE_M,
        "head clearance violated: {report:?}"
    );
    assert!(
        report.min_shoulder_clearance_m >= -CLEARANCE_VERIFY_TOLERANCE_M,
        "shoulder clearance violated: {report:?}"
    );
    assert!(report.passed, "report failed: {report:?}");
}

#[test]
fn twin_tails_emit_collar_tethers_and_inextensible_strap_constraints() {
    let groom = build_test_groom(HairFlowField::twin_tails_with_bangs());
    let binding = HairGroomPhysicsBinding::from_groom(&groom, HairGroomBridgeConfig::default())
        .expect("build twin-tail binding");

    assert!(binding.tie_group_count >= 1);
    let strap_count = binding
        .avbd_constraints
        .distances
        .iter()
        .filter(|d| d.kind == AvbdHairDistanceKind::InextensibleStrap)
        .count();
    let stretch_count = binding
        .avbd_constraints
        .distances
        .iter()
        .filter(|d| d.kind == AvbdHairDistanceKind::ClothStretch)
        .count();
    assert!(strap_count > 0, "expected stiff collar strap constraints");
    assert!(stretch_count > 0, "expected compliant stretch constraints");

    let collar_anchor_count = binding
        .avbd_constraints
        .vertex_bindings
        .iter()
        .filter(|v| v.is_collar_anchor)
        .count();
    assert!(collar_anchor_count >= 1);

    // JSON round-trip preserves exact constraint structure.
    let json = serde_json::to_string(&binding.avbd_constraints).expect("serialize avbd");
    assert!(json.is_ascii());
    let parsed: ef_vrm_summon_rig_bridge::AvbdHairConstraintSet =
        serde_json::from_str(&json).expect("deserialize avbd");
    assert_eq!(parsed, binding.avbd_constraints);
}

#[test]
fn spring_bone_chain_export_respects_arena_budgets() {
    let groom = build_test_groom(HairFlowField::center_part_layered());
    let binding = HairGroomPhysicsBinding::from_groom(&groom, HairGroomBridgeConfig::default())
        .expect("build binding");

    let chains = binding.to_spring_bone_chains(32);
    assert!(!chains.is_empty());
    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    let mut total_nodes = 0usize;
    for chain in &chains {
        validate_spring_bone_chain(chain, &skeleton).expect("valid spring-bone chain");
        assert!(chain.nodes.len() <= MAX_SPRING_BONE_CHAIN_NODES);
        total_nodes += chain.nodes.len();
    }
    assert!(total_nodes <= MAX_TOTAL_SPRING_BONE_NODES);
}

#[test]
fn pmx_blueprint_converts_to_scalp_flow_and_simulates_cleanly() {
    let bp_twin = synthetic_pmx_hair_blueprint(true);
    let derived = pmx_blueprint_to_scalp_and_flow(&bp_twin, 1.0).expect("derive twin-tail flow");
    assert!(derived.hair_bone_count >= 8);
    assert_eq!(derived.front_bone_count, 2);
    assert_eq!(derived.side_bone_count, 2);
    assert_eq!(derived.rear_bone_count, 4);
    assert_eq!(derived.detected_collar_count, 2);

    let cfg = AnyHairConfig {
        hairline: derived.hairline,
        guides: derived.guide_config,
        ..AnyHairConfig::default()
    };
    let solid = SolidHairMesh::synthetic_shell(&derived.scalp, 0.025, cfg.guides.base_length);
    let groom = build_hair_groom(derived.scalp, derived.flow, Some(&solid), cfg)
        .expect("build groom from pmx flow");
    let binding = HairGroomPhysicsBinding::from_groom(&groom, HairGroomBridgeConfig::default())
        .expect("bind pmx groom");
    let report = binding.simulate_sway_120hz(&default_shoulder_torso_triangles(), 120, 0.30, 0.10);
    assert!(report.passed, "pmx report failed: {report:?}");

    let bp_single = synthetic_pmx_hair_blueprint(false);
    let single = pmx_blueprint_to_scalp_and_flow(&bp_single, 1.0).expect("derive single-back flow");
    assert_eq!(single.detected_collar_count, 0);
    assert!(single.hair_bone_count >= 6);
}

#[test]
fn bridge_rejects_invalid_config_and_scale() {
    let groom = build_test_groom(HairFlowField::center_part_layered());
    let bad_cfg = HairGroomBridgeConfig {
        max_guide_chains: 0,
        ..HairGroomBridgeConfig::default()
    };
    assert!(HairGroomPhysicsBinding::from_groom(&groom, bad_cfg).is_err());

    let bad_stiff = HairGroomBridgeConfig {
        stretch_stiffness: f32::NAN,
        ..HairGroomBridgeConfig::default()
    };
    assert!(HairGroomPhysicsBinding::from_groom(&groom, bad_stiff).is_err());

    let bp = synthetic_pmx_hair_blueprint(false);
    assert!(pmx_blueprint_to_scalp_and_flow(&bp, 0.0).is_err());
    assert!(pmx_blueprint_to_scalp_and_flow(&bp, -1.0).is_err());
}
