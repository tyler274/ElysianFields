use std::path::Path;

use ef_hoyo_model_catalog::{
    BoneFlags, CatalogIndexOptions, CoordinateSpace, DEFAULT_MIRROR_ROOT, DisplayFrameItem,
    DrawFlags, GameId, JointKind, MorphOffset, PmxError, PmxLimits, RigidBodyMode, RigidBodyShape,
    SemanticTag, SphereMode, TextEncoding, ToonMode, WeightDeform, build_rig_blueprint,
    build_rig_blueprint_with_options, classify_bone, classify_material, extract_rig_physics,
    index_mirror, normalize_viewer_slug, parse_catalog_json, parse_pmx, parse_pmx_with_limits,
    sha256_bytes,
};

struct PmxWriter {
    buf: Vec<u8>,
    utf8: bool,
    vertex_idx_size: u8,
    small_idx_size: u8,
}

impl PmxWriter {
    fn new(
        version: f32,
        utf8: bool,
        add_vec4: u8,
        vertex_idx_size: u8,
        small_idx_size: u8,
    ) -> Self {
        let mut w = Self {
            buf: Vec::new(),
            utf8,
            vertex_idx_size,
            small_idx_size,
        };
        w.buf.extend_from_slice(b"PMX ");
        w.f32(version);
        w.u8(8);
        w.u8(u8::from(utf8));
        w.u8(add_vec4);
        w.u8(vertex_idx_size);
        w.u8(small_idx_size); // texture
        w.u8(small_idx_size); // material
        w.u8(small_idx_size); // bone
        w.u8(small_idx_size); // morph
        w.u8(small_idx_size); // rigid body
        w
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn vec2(&mut self, v: [f32; 2]) {
        for c in v {
            self.f32(c);
        }
    }

    fn vec3(&mut self, v: [f32; 3]) {
        for c in v {
            self.f32(c);
        }
    }

    fn vec4(&mut self, v: [f32; 4]) {
        for c in v {
            self.f32(c);
        }
    }

    fn text(&mut self, s: &str) {
        if self.utf8 {
            self.i32(s.len() as i32);
            self.buf.extend_from_slice(s.as_bytes());
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            self.i32((units.len() * 2) as i32);
            for u in units {
                self.buf.extend_from_slice(&u.to_le_bytes());
            }
        }
    }

    fn vidx(&mut self, v: u32) {
        match self.vertex_idx_size {
            1 => self.u8(v as u8),
            2 => self.u16(v as u16),
            4 => self.i32(v as i32),
            _ => unreachable!(),
        }
    }

    fn sidx(&mut self, v: i32) {
        match self.small_idx_size {
            1 => self.buf.push((v as i8) as u8),
            2 => self.buf.extend_from_slice(&(v as i16).to_le_bytes()),
            4 => self.i32(v),
            _ => unreachable!(),
        }
    }
}

fn build_synthetic_pmx(version: f32, utf8: bool, include_v21_extras: bool) -> Vec<u8> {
    let mut w = PmxWriter::new(version, utf8, 1, 2, 1);

    // Model info
    w.text("星穹テスト");
    w.text("Synthetic Test Model");
    w.text("テストモデル");
    w.text("Test PMX binary fixture");

    // 5 vertices covering BDEF1, BDEF2, BDEF4, SDEF, QDEF
    w.i32(5);

    // v0: BDEF1
    w.vec3([0.0, 0.0, 1.0]);
    w.vec3([0.0, 0.0, 1.0]);
    w.vec2([0.0, 0.0]);
    w.vec4([0.1, 0.2, 0.3, 0.4]);
    w.u8(0);
    w.sidx(0);
    w.f32(1.0);

    // v1: BDEF2
    w.vec3([1.0, 0.0, 1.0]);
    w.vec3([0.0, 0.0, 1.0]);
    w.vec2([1.0, 0.0]);
    w.vec4([0.2, 0.3, 0.4, 0.5]);
    w.u8(1);
    w.sidx(0);
    w.sidx(1);
    w.f32(0.75);
    w.f32(1.0);

    // v2: BDEF4 (unnormalized weights to test bridge normalization)
    w.vec3([0.0, 1.0, 1.0]);
    w.vec3([0.0, 1.0, 0.0]);
    w.vec2([0.0, 1.0]);
    w.vec4([0.3, 0.4, 0.5, 0.6]);
    w.u8(2);
    w.sidx(0);
    w.sidx(1);
    w.sidx(2);
    w.sidx(3);
    w.vec4([2.0, 1.0, 1.0, 0.0]);
    w.f32(0.5);

    // v3: SDEF
    w.vec3([1.0, 1.0, 2.0]);
    w.vec3([0.0, 0.0, -1.0]);
    w.vec2([1.0, 1.0]);
    w.vec4([0.4, 0.5, 0.6, 0.7]);
    w.u8(3);
    w.sidx(1);
    w.sidx(2);
    w.f32(0.6);
    w.vec3([0.5, 0.5, 1.0]);
    w.vec3([0.1, 0.2, 0.3]);
    w.vec3([0.4, 0.5, 0.6]);
    w.f32(1.0);

    // v4: QDEF (PMX 2.1) or BDEF1 fallback (PMX 2.0)
    w.vec3([2.0, 1.0, 0.5]);
    w.vec3([1.0, 0.0, 0.0]);
    w.vec2([0.5, 0.5]);
    w.vec4([0.5, 0.6, 0.7, 0.8]);
    if include_v21_extras {
        w.u8(4);
        w.sidx(0);
        w.sidx(1);
        w.sidx(2);
        w.sidx(3);
        w.vec4([0.25, 0.25, 0.25, 0.25]);
    } else {
        w.u8(0);
        w.sidx(2);
    }
    w.f32(1.0);

    // Indices: 2 triangles (6 indices)
    w.i32(6);
    for idx in [0u32, 1, 2, 2, 1, 3] {
        w.vidx(idx);
    }

    // Textures
    w.i32(2);
    w.text("tex/stockings.png");
    w.text("tex/sphere.bmp");

    // Materials (2)
    w.i32(2);
    // Mat 0: Stockings + Garter + Lace
    w.text("黑丝蕾丝吊带");
    w.text("Stockings_Garter_Lace");
    w.vec4([1.0, 1.0, 1.0, 0.9]);
    w.vec3([0.5, 0.5, 0.5]);
    w.f32(10.0);
    w.vec3([0.2, 0.2, 0.2]);
    w.u8(DrawFlags::NO_CULL | DrawFlags::DRAW_EDGE);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.8);
    w.sidx(0);
    w.sidx(1);
    w.u8(1); // Multiply sphere
    w.u8(1); // Internal toon
    w.u8(2);
    w.text("memo0");
    w.i32(3);

    // Mat 1: Abyssal void
    w.text("深渊虚空");
    w.text("Abyssal_Void_Cloak");
    w.vec4([0.1, 0.0, 0.2, 1.0]);
    w.vec3([0.8, 0.8, 1.0]);
    w.f32(24.0);
    w.vec3([0.1, 0.1, 0.2]);
    w.u8(DrawFlags::GROUND_SHADOW);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.0);
    w.sidx(-1);
    w.sidx(-1);
    w.u8(0); // Disabled sphere
    w.u8(0); // Shared texture toon
    w.sidx(0);
    w.text("memo1");
    w.i32(3);

    // Bones (4): root, hair chain bone, garter strap L, IK foot L
    w.i32(4);

    // Bone 0: Root
    w.text("全ての親");
    w.text("Root");
    w.vec3([0.0, 0.0, 0.0]);
    w.sidx(-1);
    w.i32(0);
    w.u16(BoneFlags::ROTATABLE | BoneFlags::TRANSLATABLE | BoneFlags::VISIBLE | BoneFlags::ENABLED);
    w.vec3([0.0, 1.0, 0.0]);

    // Bone 1: Hair bone with inherit + fixed axis + local axis + external parent
    w.text("前髪1");
    w.text("Hair_Bang_01");
    w.vec3([0.0, 1.5, 0.2]);
    w.sidx(0);
    w.i32(1);
    w.u16(
        BoneFlags::TAIL_IS_BONE
            | BoneFlags::ROTATABLE
            | BoneFlags::INHERIT_ROTATION
            | BoneFlags::FIXED_AXIS
            | BoneFlags::LOCAL_AXIS
            | BoneFlags::EXTERNAL_PARENT,
    );
    w.sidx(2); // tail bone
    w.sidx(0); // inherit parent
    w.f32(0.5); // inherit ratio
    w.vec3([0.0, 1.0, 0.0]); // fixed axis
    w.vec3([1.0, 0.0, 0.0]); // local x
    w.vec3([0.0, 0.0, 1.0]); // local z
    w.i32(42); // external parent key

    // Bone 2: Garter strap left
    w.text("左腿环吊带");
    w.text("Garter_Strap_L");
    w.vec3([-0.15, 0.65, 0.05]);
    w.sidx(0);
    w.i32(0);
    w.u16(BoneFlags::ROTATABLE | BoneFlags::ENABLED);
    w.vec3([0.0, -0.1, 0.0]);

    // Bone 3: IK bone with 1 constrained link
    w.text("左足IK");
    w.text("Foot_IK_L");
    w.vec3([-0.15, 0.0, 0.0]);
    w.sidx(0);
    w.i32(2);
    w.u16(BoneFlags::IK | BoneFlags::TRANSLATABLE);
    w.vec3([0.0, 0.0, -0.1]);
    w.sidx(2); // IK target
    w.i32(40); // loops
    w.f32(0.25); // limit radian
    w.i32(1); // 1 link
    w.sidx(0); // link bone
    w.u8(1); // has limits
    w.vec3([-0.5, -0.1, -0.1]);
    w.vec3([0.5, 0.1, 0.1]);

    // Morphs
    let morph_count = if include_v21_extras { 7 } else { 5 };
    w.i32(morph_count);

    // 0: Vertex morph
    w.text("あ");
    w.text("Mouth_A");
    w.u8(3); // Mouth panel
    w.u8(1); // Vertex
    w.i32(1);
    w.vidx(0);
    w.vec3([0.0, -0.05, 0.01]);

    // 1: Group morph referencing morph 0
    w.text("笑顔");
    w.text("Smile");
    w.u8(2); // Eye panel
    w.u8(0); // Group
    w.i32(1);
    w.sidx(0);
    w.f32(0.8);

    // 2: Bone morph
    w.text("髪揺れ");
    w.text("Hair_Offset");
    w.u8(4); // Other panel
    w.u8(2); // Bone
    w.i32(1);
    w.sidx(1);
    w.vec3([0.01, 0.02, 0.03]);
    w.vec4([0.0, 0.0, 0.0, 1.0]);

    // 3: UV morph (slot 0)
    w.text("UVズレ");
    w.text("UV_Shift");
    w.u8(4);
    w.u8(3); // UV
    w.i32(1);
    w.vidx(1);
    w.vec4([0.1, 0.2, 0.0, 0.0]);

    // 4: Material morph
    w.text("材質色");
    w.text("Mat_Tint");
    w.u8(4);
    w.u8(8); // Material
    w.i32(1);
    w.sidx(0);
    w.u8(1); // add
    w.vec4([0.1, 0.1, 0.1, 0.0]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(1.0);
    w.vec3([0.0, 0.0, 0.0]);
    w.vec4([0.0, 0.0, 0.0, 0.0]);
    w.f32(0.0);
    w.vec4([1.0, 1.0, 1.0, 1.0]);
    w.vec4([1.0, 1.0, 1.0, 1.0]);
    w.vec4([1.0, 1.0, 1.0, 1.0]);

    if include_v21_extras {
        // 5: Flip morph (PMX 2.1)
        w.text("フリップ");
        w.text("Flip_Test");
        w.u8(4);
        w.u8(9);
        w.i32(1);
        w.sidx(0);
        w.f32(0.5);

        // 6: Impulse morph (PMX 2.1)
        w.text("インパルス");
        w.text("Impulse_Test");
        w.u8(4);
        w.u8(10);
        w.i32(1);
        w.sidx(1);
        w.u8(1);
        w.vec3([0.0, 1.0, 0.0]);
        w.vec3([0.1, 0.0, 0.0]);
    }

    // Display frames (2)
    w.i32(2);
    w.text("Root");
    w.text("Root");
    w.u8(1); // special
    w.i32(1);
    w.u8(0); // bone
    w.sidx(0);

    w.text("表情");
    w.text("Facial");
    w.u8(1);
    w.i32(1);
    w.u8(1); // morph
    w.sidx(0);

    // Rigid Bodies (3): Static torso sphere, Dynamic hair capsule, BoneAligned bust box
    w.i32(3);
    // rb0: static collider
    w.text("上半身");
    w.text("UpperBody_Collider");
    w.sidx(0);
    w.u8(1);
    w.u16(0x0002);
    w.u8(0); // Sphere
    w.vec3([0.2, 0.0, 0.0]);
    w.vec3([0.0, 1.2, 0.0]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.0);
    w.f32(0.5);
    w.f32(0.5);
    w.f32(0.0);
    w.f32(0.5);
    w.u8(0); // Static

    // rb1: dynamic hair capsule
    w.text("髪剛体1");
    w.text("Hair_Chain_01");
    w.sidx(1);
    w.u8(2);
    w.u16(0x0004);
    w.u8(2); // Capsule
    w.vec3([0.05, 0.3, 0.0]);
    w.vec3([0.0, 1.4, 0.2]);
    w.vec3([0.1, 0.2, 0.3]);
    w.f32(0.5);
    w.f32(0.2);
    w.f32(0.3);
    w.f32(0.0);
    w.f32(0.4);
    w.u8(1); // Dynamic

    // rb2: bone-aligned bust jiggle box
    w.text("左胸揺れ");
    w.text("Bust_Jiggle_L");
    w.sidx(2);
    w.u8(3);
    w.u16(0x0008);
    w.u8(1); // Box
    w.vec3([0.08, 0.09, 0.07]);
    w.vec3([-0.1, 1.15, 0.12]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.3);
    w.f32(0.4);
    w.f32(0.4);
    w.f32(0.05);
    w.f32(0.3);
    w.u8(2); // BoneAligned

    // Joints (2)
    w.i32(2);
    // j0: Spring6Dof linking static upper body to dynamic hair chain
    w.text("髪ジョイント");
    w.text("Hair_Spring_01");
    w.u8(0); // Spring6Dof
    w.sidx(0);
    w.sidx(1);
    w.vec3([0.0, 1.45, 0.18]);
    w.vec3([0.0, 0.1, 0.2]);
    w.vec3([-0.01, -0.02, -0.03]);
    w.vec3([0.01, 0.02, 0.03]);
    w.vec3([-0.4, -0.3, -0.2]);
    w.vec3([0.4, 0.3, 0.2]);
    w.vec3([10.0, 20.0, 30.0]);
    w.vec3([40.0, 50.0, 60.0]);

    // j1: Hinge (v2.1) or Spring6Dof (v2.0) for bust jiggle
    w.text("胸ジョイント");
    w.text("Bust_Spring_L");
    w.u8(if include_v21_extras { 5 } else { 0 });
    w.sidx(0);
    w.sidx(2);
    w.vec3([-0.1, 1.15, 0.1]);
    w.vec3([0.0, 0.0, 0.0]);
    w.vec3([-0.02, -0.02, -0.02]);
    w.vec3([0.02, 0.02, 0.02]);
    w.vec3([-0.2, -0.2, -0.2]);
    w.vec3([0.2, 0.2, 0.2]);
    w.vec3([15.0, 15.0, 15.0]);
    w.vec3([25.0, 25.0, 25.0]);

    w.buf
}

#[test]
fn pmx_20_utf16le_roundtrip() {
    let bytes = build_synthetic_pmx(2.0, false, false);
    let model = parse_pmx(&bytes).expect("valid PMX 2.0 should parse");
    model
        .validate_references()
        .expect("references should validate");

    assert!(!model.header.encoding_is_utf8());
    assert_eq!(model.header.globals.encoding, TextEncoding::Utf16Le);
    assert_eq!(model.header.globals.additional_vec4_count, 1);
    assert_eq!(model.name, "星穹テスト");
    assert_eq!(model.name_en, "Synthetic Test Model");
    assert_eq!(model.vertices.len(), 5);
    assert!(matches!(
        model.vertices[0].weight_deform,
        WeightDeform::Bdef1 { bone0: Some(0) }
    ));
    assert!(matches!(
        model.vertices[1].weight_deform,
        WeightDeform::Bdef2 {
            bone0: Some(0),
            bone1: Some(1),
            ..
        }
    ));
    assert!(matches!(
        model.vertices[2].weight_deform,
        WeightDeform::Bdef4 { .. }
    ));
    assert!(matches!(
        model.vertices[3].weight_deform,
        WeightDeform::Sdef { .. }
    ));
    assert_eq!(model.indices.len(), 6);
    assert_eq!(model.textures.len(), 2);
    assert_eq!(model.materials.len(), 2);
    assert_eq!(model.materials[0].sphere_mode, SphereMode::Multiply);
    assert_eq!(model.materials[0].toon_mode, ToonMode::InternalToon(2));
    assert_eq!(
        model.materials[1].toon_mode,
        ToonMode::SharedTexture(Some(0))
    );
    assert_eq!(model.bones.len(), 4);
    assert_eq!(model.bones[1].external_parent_key, Some(42));
    assert_eq!(model.bones[3].ik.as_ref().expect("ik").links.len(), 1);
    assert_eq!(model.morphs.len(), 5);
    assert_eq!(model.display_frames.len(), 2);
    assert_eq!(
        model.display_frames[0].items[0],
        DisplayFrameItem::Bone(Some(0))
    );
    assert_eq!(model.rigid_bodies.len(), 3);
    assert_eq!(model.rigid_bodies[0].shape, RigidBodyShape::Sphere);
    assert_eq!(model.rigid_bodies[0].mode, RigidBodyMode::Static);
    assert_eq!(model.rigid_bodies[1].shape, RigidBodyShape::Capsule);
    assert_eq!(model.rigid_bodies[1].mode, RigidBodyMode::Dynamic);
    assert_eq!(model.rigid_bodies[2].shape, RigidBodyShape::Box);
    assert_eq!(model.rigid_bodies[2].mode, RigidBodyMode::BoneAligned);
    assert_eq!(model.joints.len(), 2);
    assert_eq!(model.joints[0].kind, JointKind::Spring6Dof);
    assert_eq!(model.trailing_bytes, 0);
}

#[test]
fn pmx_21_utf8_qdef_and_extended_morphs_roundtrip() {
    let bytes = build_synthetic_pmx(2.1, true, true);
    let model = parse_pmx(&bytes).expect("valid PMX 2.1 should parse");
    model
        .validate_references()
        .expect("references should validate");

    assert!(model.header.is_v2_1());
    assert_eq!(model.header.globals.encoding, TextEncoding::Utf8);
    assert!(matches!(
        model.vertices[4].weight_deform,
        WeightDeform::Qdef { .. }
    ));
    assert_eq!(model.morphs.len(), 7);
    assert!(matches!(
        model.morphs[5].offsets[0],
        MorphOffset::Flip {
            morph_index: Some(0),
            ..
        }
    ));
    assert!(matches!(
        model.morphs[6].offsets[0],
        MorphOffset::Impulse {
            rigid_body_index: Some(1),
            local_flag: 1,
            ..
        }
    ));
    assert_eq!(model.joints[1].kind, JointKind::Hinge);
}

#[test]
fn pmx_negative_and_bounds_tests() {
    assert!(matches!(parse_pmx(b"BAD!"), Err(PmxError::InvalidMagic(_))));

    let mut bad_ver = build_synthetic_pmx(2.0, true, false);
    bad_ver[4..8].copy_from_slice(&3.5f32.to_le_bytes());
    assert!(matches!(
        parse_pmx(&bad_ver),
        Err(PmxError::UnsupportedVersion(_))
    ));

    let valid = build_synthetic_pmx(2.0, true, false);
    let truncated = &valid[..valid.len() / 2];
    assert!(matches!(
        parse_pmx(truncated),
        Err(PmxError::UnexpectedEof { .. })
    ));

    let mut bad_encoding = valid.clone();
    bad_encoding[9] = 9;
    assert!(matches!(
        parse_pmx(&bad_encoding),
        Err(PmxError::InvalidTextEncoding(9))
    ));

    let mut bad_idx_size = valid.clone();
    bad_idx_size[11] = 3;
    assert!(matches!(
        parse_pmx(&bad_idx_size),
        Err(PmxError::InvalidIndexSize {
            field: "vertex",
            size: 3
        })
    ));

    let limits = PmxLimits {
        max_vertices: 2,
        ..PmxLimits::default()
    };
    assert!(matches!(
        parse_pmx_with_limits(&valid, limits),
        Err(PmxError::LimitExceeded {
            field: "vertices",
            ..
        })
    ));

    // Huge hostile vertex count in otherwise tiny buffer must fail safely.
    let mut w = PmxWriter::new(2.0, true, 0, 2, 1);
    w.text("a");
    w.text("b");
    w.text("c");
    w.text("d");
    w.i32(i32::MAX);
    assert!(matches!(
        parse_pmx(&w.buf),
        Err(PmxError::LimitExceeded {
            field: "vertices",
            ..
        })
    ));
}

#[test]
fn cjk_en_classifier_and_rig_extraction() {
    let hosiery = classify_material("黑丝蕾丝吊带", "Black_Stockings_Garter_Lace");
    assert!(hosiery.contains(&SemanticTag::HosieryStockings));
    assert!(hosiery.contains(&SemanticTag::GarterStrap));
    assert!(hosiery.contains(&SemanticTag::LaceTrim));

    assert!(
        classify_material("肉感食い込み", "Thigh_Skindentation")
            .contains(&SemanticTag::SkindentationZone)
    );
    assert!(classify_bone("右胸揺れ", "Bust_Jiggle_R").contains(&SemanticTag::SoftTissueJiggle));
    assert!(classify_bone("ツインテ髪1", "TwinTail_Hair_01").contains(&SemanticTag::HairChain));
    assert!(
        classify_material("プリーツスカート", "Pleated_Skirt").contains(&SemanticTag::SkirtCloth)
    );
    assert!(classify_material("深渊星云", "Abyssal_Void_Rift").contains(&SemanticTag::AbyssalVoid));

    let brows = classify_material("眉毛まつ毛", "Eyebrow_Eyelash");
    assert!(brows.contains(&SemanticTag::FaceStencil));
    assert!(!brows.contains(&SemanticTag::EyeHighlight));

    let eye = classify_material("瞳ハイライト", "Eye_Highlight");
    assert!(eye.contains(&SemanticTag::EyeHighlight));

    assert_eq!(
        classify_material("金属バックル", "Metal_Buckle"),
        vec![SemanticTag::StandardBody]
    );

    let bytes = build_synthetic_pmx(2.1, true, true);
    let model = parse_pmx(&bytes).expect("parse ok");
    let extraction = extract_rig_physics(&model);
    assert_eq!(extraction.collider_proxies.len(), 1);
    assert_eq!(extraction.spring_chains.len(), 2);
    assert_eq!(extraction.garter_straps.len(), 1);
    assert_eq!(extraction.jiggle_groups.len(), 1);
    assert_eq!(extraction.skindentation_zones.len(), 1);
    assert_eq!(extraction.abyssal_void_materials, vec![1]);
}

#[test]
fn bevy_bridge_coordinate_and_weight_conversion() {
    let bytes = build_synthetic_pmx(2.1, true, true);
    let model = parse_pmx(&bytes).expect("parse ok");

    let rh = build_rig_blueprint(&model).expect("rh blueprint ok");
    assert_eq!(rh.coordinate_space, CoordinateSpace::BevyRightHanded);
    assert_eq!(rh.mesh.positions[0], [0.0, 0.0, -1.0]);
    assert_eq!(&rh.mesh.indices[0..3], &[0, 2, 1]);
    assert_eq!(rh.mesh.sdef_params.len(), 1);
    assert_eq!(rh.mesh.sdef_params[0].vertex_index, 3);
    let w_sum: f32 = rh.mesh.joint_weights[2].iter().sum();
    assert!((w_sum - 1.0).abs() < 1e-5);
    assert_eq!(
        rh.skeleton.bones[1].inverse_bindpose[3],
        [0.0, -1.5, 0.2, 1.0]
    );
    assert_eq!(rh.physics.colliders.len(), 3);
    assert_eq!(rh.physics.joints.len(), 2);
    assert_eq!(rh.mesh.submeshes.len(), 2);
    assert!(rh.mesh.submeshes[0].double_sided);
    assert!(rh.mesh.submeshes[0].alpha_cutout_hint);

    let lh = build_rig_blueprint_with_options(
        &model,
        ef_hoyo_model_catalog::BlueprintOptions {
            coordinate_space: CoordinateSpace::PmxLeftHanded,
        },
    )
    .expect("lh blueprint ok");
    assert_eq!(lh.mesh.positions[0], [0.0, 0.0, 1.0]);
    assert_eq!(&lh.mesh.indices[0..3], &[0, 1, 2]);
}

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        sha256_bytes(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_bytes(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn phoshco_catalog_parsing_requested_roster() {
    assert_eq!(normalize_viewer_slug("Dr. Ratio"), "drratio");
    assert_eq!(
        normalize_viewer_slug("March 7th (The Hunt)"),
        "march7ththehunt"
    );
    assert_eq!(normalize_viewer_slug("Kafka (ZZZ)"), "kafkazzz");
    assert_eq!(normalize_viewer_slug("The%20Herta"), "theherta");

    let genshin_json = r#"[
        {"id":1001,"name":"Anastasya","weaponType":"Catalyst","element":"Cryo","gender":"Female","rarity":5,"region":"Snezhnaya","directory":"gi/chars/Anastasya","image":"Genshin/Anastasya.png","pmx":"Anastasya.pmx"},
        {"id":1002,"name":"Escoffier","weaponType":"Polearm","element":"Cryo","gender":"Female","rarity":5,"region":"Fontaine","directory":"gi/chars/Escoffier","image":"Genshin/Escoffier.png","pmx":"Escoffier.pmx"},
        {"id":1003,"name":"Sandrone","weaponType":"Catalyst","element":"Geo","gender":"Female","rarity":5,"region":"Snezhnaya","directory":"gi/chars/Sandrone","image":"Genshin/Sandrone.png","pmx":"Sandrone.pmx"},
        {"id":1004,"name":"Skirk","weaponType":"Sword","element":"Cryo","gender":"Female","rarity":5,"region":"Abyss","directory":"gi/chars/Skirk","image":"Genshin/Skirk.png","pmx":"Skirk.pmx"}
    ]"#;
    let zzz_json = r#"[
        {"id":3001,"name":"Yixuan","weaponType":"Anomaly","element":"Ether","gender":"Female","rarity":5,"region":"Waifei","directory":"zzz/chars/Yixuan","image":"ZZZ/Yixuan.png","pmx":"Yixuan.pmx"},
        {"id":3002,"name":"Kafka (ZZZ)","weaponType":"Attack","element":"Electric","gender":"Female","rarity":5,"region":"New Eridu","directory":"zzz/chars/Kafka","image":"ZZZ/Kafka.png","pmx":"Kafka.pmx"}
    ]"#;
    let hsr_json = r#"[
        {"id":2001,"name":"Aglaea","weaponType":"Remembrance","element":"Lightning","gender":"Female","rarity":5,"directory":"hsr/chars/Aglaea","image":"HSR/Aglaea.png","pmx":"Aglaea.pmx"},
        {"id":2002,"name":"Phainon","weaponType":"Destruction","element":"Physical","gender":"Male","rarity":5,"directory":"hsr/chars/Phainon","image":"HSR/Phainon.png","pmx":"Phainon.pmx"},
        {"id":2003,"name":"The Herta","weaponType":"Erudition","element":"Ice","gender":"Female","rarity":5,"directory":"hsr/chars/The Herta","image":"HSR/The Herta.png","pmx":"The Herta.pmx"},
        {"id":2004,"name":"Black Swan","weaponType":"Nihility","element":"Wind","gender":"Female","rarity":5,"directory":"hsr/chars/Black Swan","image":"HSR/Black Swan.png","pmx":"Black Swan.pmx"},
        {"id":2005,"name":"Kafka","weaponType":"Nihility","element":"Lightning","gender":"Female","rarity":5,"directory":"hsr/chars/Kafka","image":"HSR/Kafka.png","pmx":"Kafka.pmx"},
        {"id":2006,"name":"Firefly","weaponType":"Destruction","element":"Fire","gender":"Female","rarity":5,"directory":"hsr/chars/Firefly","image":"HSR/Firefly.png","pmx":"Firefly.pmx"},
        {"id":2007,"name":"Bronya","weaponType":"Harmony","element":"Wind","gender":"Female","rarity":5,"directory":"hsr/chars/Bronya","image":"HSR/Bronya.png","pmx":"Bronya.pmx"},
        {"id":2008,"name":"Herta","weaponType":"Erudition","element":"Ice","gender":"Female","rarity":4,"directory":"hsr/chars/Herta","image":"HSR/Herta.png","pmx":"Herta.pmx"},
        {"id":2009,"name":"Aeon Aha","weaponType":"Others","element":"Elation","gender":"Others","rarity":5,"directory":"hsr/chars/Aeon Aha","image":"HSR/Aeon Aha.png","pmx":"Aeon Aha.pmx","exception":true}
    ]"#;

    let gi = parse_catalog_json(GameId::Genshin, genshin_json, false).expect("genshin parse");
    let zzz = parse_catalog_json(GameId::Zzz, zzz_json, false).expect("zzz parse");
    let hsr = parse_catalog_json(GameId::Hsr, hsr_json, false).expect("hsr parse");

    let expected_gi = ["Anastasya", "Escoffier", "Sandrone", "Skirk"];
    for name in expected_gi {
        assert!(gi.iter().any(|c| c.name == name), "missing GI char {name}");
    }
    for name in ["Yixuan", "Kafka (ZZZ)"] {
        assert!(
            zzz.iter().any(|c| c.name == name),
            "missing ZZZ char {name}"
        );
    }
    for name in [
        "Aglaea",
        "Phainon",
        "The Herta",
        "Black Swan",
        "Kafka",
        "Firefly",
        "Bronya",
        "Herta",
        "Aeon Aha",
    ] {
        assert!(
            hsr.iter().any(|c| c.name == name),
            "missing HSR char {name}"
        );
    }
    assert!(
        hsr.iter()
            .find(|c| c.name == "Aeon Aha")
            .expect("aha")
            .exception
    );
}

#[test]
fn opportunistic_offline_mirror_smoke_test() {
    let mirror = Path::new(DEFAULT_MIRROR_ROOT);
    let hsr_json = mirror.join("hsr/hsr.json");
    if !hsr_json.is_file() {
        eprintln!(
            "skipping opportunistic mirror smoke test: {} not present yet",
            hsr_json.display()
        );
        return;
    }

    let index = index_mirror(
        mirror,
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: true,
        },
    )
    .expect("offline mirror index should succeed");
    assert!(
        !index.entries.is_empty(),
        "expected at least one catalog entry"
    );

    let target_slugs = [
        "anastasya",
        "escoffier",
        "sandrone",
        "skirk",
        "yixuan",
        "kafkazzz",
        "aglaea",
        "phainon",
        "theherta",
        "blackswan",
        "kafka",
        "firefly",
        "bronya",
        "herta",
        "aeonaha",
    ];
    let mut parsed_count = 0usize;
    for slug in target_slugs {
        let Some(entry) = index.find_by_slug(slug) else {
            panic!("expected requested character slug '{slug}' in local mirror");
        };
        if entry.pmx.exists {
            let pmx_path = entry.pmx.path.as_deref().expect("pmx path");
            let bytes = std::fs::read(pmx_path).expect("read mirrored pmx");
            let model = parse_pmx(&bytes).unwrap_or_else(|err| {
                panic!("failed to parse real PMX for {slug} ({pmx_path}): {err}")
            });
            assert!(!model.vertices.is_empty(), "{slug} has zero vertices");
            let bp = build_rig_blueprint(&model)
                .unwrap_or_else(|err| panic!("failed to build blueprint for {slug}: {err}"));
            assert_eq!(bp.mesh.positions.len(), model.vertices.len());
            parsed_count += 1;
        }
    }
    assert!(
        parsed_count >= 1,
        "expected to parse at least one mirrored PMX"
    );
    println!(
        "real mirror verified: total_entries={}, skins={}, present_pmx={}, present_portraits={}, parsed_requested={parsed_count}/{}",
        index.summary.total_entries,
        index.summary.skin_entries,
        index.summary.present_pmx_count,
        index.summary.present_portrait_count,
        target_slugs.len()
    );
}

trait HeaderExt {
    fn encoding_is_utf8(&self) -> bool;
}

impl HeaderExt for ef_hoyo_model_catalog::PmxHeader {
    fn encoding_is_utf8(&self) -> bool {
        self.globals.encoding == TextEncoding::Utf8
    }
}
