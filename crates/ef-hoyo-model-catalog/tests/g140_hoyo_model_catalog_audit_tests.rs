//! Regression tests for `ef-hoyo-model-catalog` audit hardening:
//! finite `avian3d` collider dimensions, `f64`-widened `Bdef4`/`Qdef` weight
//! normalization on extreme finite weights, and PMX/catalog boundary checks.
#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::{
    ColliderShapeBlueprint, PmxGlobals, PmxHeader, PmxLimits, PmxModel, RigidBody, RigidBodyMode,
    RigidBodyShape, TextEncoding, Vertex, WeightDeform, build_rig_blueprint, parse_pmx_with_limits,
};

fn minimal_model(weights: WeightDeform, rigid_body_size: [f32; 3]) -> PmxModel {
    PmxModel {
        header: PmxHeader {
            version: 2.0,
            globals: PmxGlobals {
                encoding: TextEncoding::Utf8,
                additional_vec4_count: 0,
                vertex_index_size: 1,
                texture_index_size: 1,
                material_index_size: 1,
                bone_index_size: 1,
                morph_index_size: 1,
                rigid_body_index_size: 1,
                extra_bytes: Vec::new(),
            },
        },
        name: "audit".to_owned(),
        name_en: "audit".to_owned(),
        comment: String::new(),
        comment_en: String::new(),
        vertices: vec![Vertex {
            position: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            additional_uvs: Vec::new(),
            weight_deform: weights,
            edge_scale: 1.0,
        }],
        indices: Vec::new(),
        textures: Vec::new(),
        materials: Vec::new(),
        bones: Vec::new(),
        morphs: Vec::new(),
        display_frames: Vec::new(),
        rigid_bodies: vec![RigidBody {
            name: "rb".to_owned(),
            name_en: "rb".to_owned(),
            bone_index: None,
            group: 0,
            non_collision_mask: 0,
            shape: RigidBodyShape::Capsule,
            size: rigid_body_size,
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            mass: 1.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            restitution: 0.0,
            friction: 0.0,
            mode: RigidBodyMode::Static,
        }],
        joints: Vec::new(),
        trailing_bytes: 0,
    }
}

#[test]
fn rig_blueprint_normalizes_f32_max_bdef4_weights_and_sanitizes_inf_colliders() {
    let model = minimal_model(
        WeightDeform::Bdef4 {
            bones: [Some(0), Some(0), None, None],
            weights: [f32::MAX, f32::MAX, f32::NAN, f32::INFINITY],
        },
        [f32::INFINITY, f32::NAN, -1.0],
    );

    let bp = build_rig_blueprint(&model).expect("blueprint build should succeed");
    let w = bp.mesh.joint_weights[0];
    let sum: f32 = w.iter().sum();
    assert!(w.iter().all(|c| c.is_finite()));
    assert!((sum - 1.0).abs() < 1e-5, "expected unit sum, got {sum}");
    assert!((w[0] - 0.5).abs() < 1e-5);
    assert!((w[1] - 0.5).abs() < 1e-5);

    match bp.physics.colliders[0].shape {
        ColliderShapeBlueprint::Capsule {
            radius,
            half_height,
        } => {
            assert_eq!(radius, 0.0);
            assert_eq!(half_height, 0.0);
        }
        other => panic!("expected capsule collider, got {other:?}"),
    }
}

#[test]
fn pmx_parser_rejects_oversized_input_and_non_finite_version() {
    let limits = PmxLimits {
        max_file_bytes: 8,
        ..PmxLimits::default()
    };
    assert!(parse_pmx_with_limits(&[0u8; 9], limits).is_err());

    let mut nan_ver = Vec::new();
    nan_ver.extend_from_slice(b"PMX ");
    nan_ver.extend_from_slice(&f32::NAN.to_le_bytes());
    nan_ver.extend_from_slice(&[8, 1, 0, 1, 1, 1, 1, 1, 1]);
    assert!(parse_pmx_with_limits(&nan_ver, PmxLimits::default()).is_err());
}
