#![forbid(unsafe_code)]
//! G146.9 end-to-end offline QA tests for `ef-hoyo-model-catalog`:
//! - Synthetic PMX fixture -> `parse_pmx` -> `build_rig_blueprint_with_options`
//! - Non-finite PMX vertex/rigid-body/joint floats sanitized so JSON never emits `null`
//! - Catalog path resolution blocks invisible/bidi, percent-encoded, and URI scheme payloads
//! - Garter/skindentation/jiggle audit + Commercial replacement-prompt gate + deterministic digests

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_model_catalog::{
    BlueprintOptions, BoneFlags, CatalogIndexOptions, CharacterRigArchetype,
    CommercialReplacementSpec, CoordinateSpace, DrawFlags, GarterAnchorSpec, JiggleSpringSpec,
    PmxDistributionProfile, audit_skindentation_and_garter_rig, build_rig_blueprint_with_options,
    extract_rig_physics, index_mirror, parse_pmx, resolve_pmx_archetype_license, sha256_bytes,
};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct PmxBuf {
    data: Vec<u8>,
}

impl PmxBuf {
    fn new(version: f32) -> Self {
        let mut data = Vec::new();
        data.extend_from_slice(b"PMX ");
        data.extend_from_slice(&version.to_le_bytes());
        data.push(8); // globals length
        data.push(1); // utf-8
        data.push(1); // additional vec4 count
        data.push(2); // vertex index size
        data.push(1); // texture
        data.push(1); // material
        data.push(1); // bone
        data.push(1); // morph
        data.push(1); // rigid body
        Self { data }
    }

    fn u8(&mut self, v: u8) {
        self.data.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn i8(&mut self, v: i8) {
        self.data.push(v as u8);
    }

    fn i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_le_bytes());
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
        self.i32(s.len() as i32);
        self.data.extend_from_slice(s.as_bytes());
    }
}

fn synthetic_rig_pmx(inject_non_finite: bool) -> Vec<u8> {
    let bad = if inject_non_finite { f32::NAN } else { 1.0 };
    let inf = if inject_non_finite {
        f32::INFINITY
    } else {
        0.5
    };
    let mut w = PmxBuf::new(2.0);
    w.text("E2E_Rig");
    w.text("E2E_Rig_EN");
    w.text("Synthetic hosiery and garter fixture");
    w.text("Offline test fixture");

    // 3 vertices (1 triangle)
    w.i32(3);
    for (pos, norm, uv) in [
        ([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, bad]),
        ([1.0, 0.0, 1.0], [bad, 0.0, 1.0], [1.0, 0.0]),
        ([0.0, 1.0, inf], [0.0, 1.0, 0.0], [0.0, 1.0]),
    ] {
        w.vec3(pos);
        w.vec3(norm);
        w.vec2(uv);
        w.vec4([0.1, bad, 0.2, 0.3]);
        w.u8(0); // BDEF1
        w.i8(0);
        w.f32(1.0);
    }

    // 1 triangle
    w.i32(3);
    w.u16(0);
    w.u16(1);
    w.u16(2);

    // 1 texture
    w.i32(1);
    w.text("tex/hosiery.png");

    // 1 material (hosiery + garter + lace)
    w.i32(1);
    w.text("Stockings_Garter_Lace");
    w.text("Stockings_Garter_Lace");
    w.vec4([1.0, 1.0, 1.0, 0.85]);
    w.vec3([0.5, 0.5, 0.5]);
    w.f32(12.0);
    w.vec3([0.2, 0.2, 0.2]);
    w.u8(DrawFlags::NO_CULL);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.0);
    w.i8(0);
    w.i8(-1);
    w.u8(0);
    w.u8(1);
    w.u8(0);
    w.text("");
    w.i32(3);

    // 2 bones (root + hair/garter)
    w.i32(2);
    w.text("Root");
    w.text("Root");
    w.vec3([0.0, 0.0, 0.0]);
    w.i8(-1);
    w.i32(0);
    w.u16(BoneFlags::ROTATABLE | BoneFlags::TRANSLATABLE | BoneFlags::VISIBLE | BoneFlags::ENABLED);
    w.vec3([0.0, 1.0, 0.0]);

    w.text("Garter_Hair_L");
    w.text("Garter_Hair_L");
    w.vec3([0.1, bad, 0.2]);
    w.i8(0);
    w.i32(0);
    w.u16(BoneFlags::ROTATABLE | BoneFlags::VISIBLE | BoneFlags::ENABLED);
    w.vec3([0.0, -0.2, 0.0]);

    // 0 morphs, 0 display frames
    w.i32(0);
    w.i32(0);

    // 1 rigid body
    w.i32(1);
    w.text("Garter_Body");
    w.text("Garter_Body");
    w.i8(1);
    w.u8(1);
    w.u16(0);
    w.u8(2); // capsule
    w.vec3([bad, 0.4, 0.0]);
    w.vec3([0.1, 0.5, inf]);
    w.vec3([0.0, bad, 0.0]);
    w.f32(bad); // mass
    w.f32(-1.0); // linear damping
    w.f32(inf); // angular damping
    w.f32(bad); // restitution
    w.f32(-0.5); // friction
    w.u8(1); // dynamic

    // 1 joint
    w.i32(1);
    w.text("Garter_Joint");
    w.text("Garter_Joint");
    w.u8(0); // Spring6Dof
    w.i8(0);
    w.i8(0);
    w.vec3([0.0, bad, 0.1]);
    w.vec3([inf, 0.0, 0.0]);
    w.vec3([-0.1, bad, -0.2]);
    w.vec3([0.1, 0.2, inf]);
    w.vec3([-0.2, -0.2, -0.2]);
    w.vec3([0.2, 0.2, 0.2]);
    w.vec3([bad, -2.0, 5.0]);
    w.vec3([1.0, inf, -1.0]);

    w.data
}

#[test]
fn blueprint_sanitizes_non_finite_pmx_floats_and_preserves_determinism() {
    let raw = synthetic_rig_pmx(true);
    let model = parse_pmx(&raw).expect("parse synthetic pmx");
    let bp_a = build_rig_blueprint_with_options(
        &model,
        BlueprintOptions {
            coordinate_space: CoordinateSpace::BevyRightHanded,
        },
    )
    .expect("build blueprint a");
    let bp_b = build_rig_blueprint_with_options(
        &model,
        BlueprintOptions {
            coordinate_space: CoordinateSpace::BevyRightHanded,
        },
    )
    .expect("build blueprint b");

    let json_a = serde_json::to_string(&bp_a).expect("serialize blueprint a");
    let json_b = serde_json::to_string(&bp_b).expect("serialize blueprint b");
    assert_eq!(
        sha256_bytes(json_a.as_bytes()),
        sha256_bytes(json_b.as_bytes())
    );
    assert!(!json_a.contains("NaN"));
    assert!(!json_a.contains("inf"));

    for p in &bp_a.mesh.positions {
        assert!(p.iter().all(|v| v.is_finite()));
    }
    for n in &bp_a.mesh.normals {
        assert!(n.iter().all(|v| v.is_finite()));
    }
    for uv in &bp_a.mesh.uvs {
        assert!(uv.iter().all(|v| v.is_finite()));
    }
    for bone in &bp_a.skeleton.bones {
        assert!(bone.bind_translation.iter().all(|v| v.is_finite()));
    }
    let col = &bp_a.physics.colliders[0];
    assert!(col.position.iter().all(|v| v.is_finite()));
    assert!(col.rotation_euler.iter().all(|v| v.is_finite()));
    assert!(col.mass >= 0.0 && col.mass.is_finite());
    assert!(col.linear_damping >= 0.0 && col.linear_damping.is_finite());
    assert!(col.angular_damping >= 0.0 && col.angular_damping.is_finite());
    assert!(col.restitution >= 0.0 && col.restitution.is_finite());
    assert!(col.friction >= 0.0 && col.friction.is_finite());

    let joint = &bp_a.physics.joints[0];
    assert!(joint.anchor_position.iter().all(|v| v.is_finite()));
    assert!(joint.anchor_rotation_euler.iter().all(|v| v.is_finite()));
    assert!(joint.linear_lower.iter().all(|v| v.is_finite()));
    assert!(joint.linear_upper.iter().all(|v| v.is_finite()));
    assert!(
        joint
            .spring_linear_stiffness
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
    );
    assert!(
        joint
            .spring_angular_stiffness
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
    );

    let ext = extract_rig_physics(&model);
    assert_eq!(ext.materials.len(), 1);
    assert!(!ext.garter_straps.is_empty());
}

#[test]
fn catalog_blocks_bidi_invisible_and_extra_uri_schemes() {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf =
        std::env::temp_dir().join(format!("ef_g146_cat_{}_{}", std::process::id(), seq));
    let hsr = root.join("hsr");
    fs::create_dir_all(&hsr).expect("create temp hsr");
    let catalog = r#"[
        {"id": 1, "name": "Bidi", "directory": "dir\u202eok", "image": "img\u200b.png", "pmx": "m\ufeff.pmx"},
        {"id": 2, "name": "SchemeBlob", "directory": "blob:https://evil/x", "image": "file:///etc/passwd", "pmx": "javascript:alert(1)"},
        {"id": 3, "name": "DoublePct", "directory": "a%252e%252e", "image": "a%253a/b.png", "pmx": "a%2f..%2fb.pmx"},
        {"id": 4, "name": "Clean", "directory": "kafka", "image": "kafka.png", "pmx": "kafka.pmx"}
    ]"#;
    fs::write(hsr.join("hsr.json"), catalog).expect("write hsr.json");

    let index = index_mirror(
        &root,
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: false,
        },
    )
    .expect("index mirror");
    let _ = fs::remove_dir_all(&root);

    assert_eq!(index.entries.len(), 4);
    for bad_idx in 0..3 {
        assert!(index.entries[bad_idx].pmx.path.is_none());
        assert!(index.entries[bad_idx].portrait.path.is_none());
    }
    assert!(index.entries[3].pmx.path.is_some());
    assert!(index.entries[3].portrait.path.is_some());
}

#[test]
fn garter_audit_digest_is_order_independent_and_commercial_gate_holds() {
    let anchors_a = [
        GarterAnchorSpec {
            anchor_id: 2,
            tension_bps: 4200,
            skindentation_um: 1800,
            strap_width_um: 12000,
        },
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: 3800,
            skindentation_um: 1500,
            strap_width_um: 10000,
        },
    ];
    let anchors_b = [anchors_a[1], anchors_a[0]];
    let springs = [JiggleSpringSpec {
        bone_id: 7,
        stiffness_bps: 5500,
        damping_bps: 1200,
        max_energy_bps: 8000,
    }];
    let comm_ok = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: 28,
        uses_original_ip_mesh: false,
    };
    let report_a = audit_skindentation_and_garter_rig(&anchors_a, &springs, &comm_ok);
    let report_b = audit_skindentation_and_garter_rig(&anchors_b, &springs, &comm_ok);
    assert!(report_a.is_clean);
    assert!(report_b.is_clean);
    assert_eq!(report_a.audit_digest_hex, report_b.audit_digest_hex);

    let res = resolve_pmx_archetype_license(
        CharacterRigArchetype::Kafka,
        PmxDistributionProfile::Commercial,
        false,
    );
    assert!(res.non_commercial_only);
    assert!(!res.pmx_allowed);
    assert!(res.blocked_awaiting_swap);
}
