#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_import::{
    BEVY_BLUEPRINT_FILE, GameFilter, Handedness, MANIFEST_SHA256_FILE, MAX_PMX_BONES,
    MAX_PMX_INDICES, MAX_PMX_MATERIALS, MAX_PMX_TEXTURES, MAX_PMX_VERTICES,
    PHYSICS_EXTRACTION_FILE, PmxLimitBoundError, export_bevy_blueprint, inspect_model,
    scan_catalog, validate_bone_hierarchy_acyclic_pure, validate_bone_parent_index_pure,
    validate_material_texture_table_pure, validate_pmx_mesh_counts_pure,
    validate_triangle_index_pure,
};
use ef_hoyo_model_catalog::DrawFlags;
use serde_json::json;

static QA_TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct QaTempDir {
    path: PathBuf,
}

impl QaTempDir {
    fn new(label: &str) -> Self {
        let id = QA_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-hoyo-import-g140-{label}-{pid}-{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for QaTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct PmxBuf {
    buf: Vec<u8>,
}

impl PmxBuf {
    fn new() -> Self {
        let mut w = Self { buf: Vec::new() };
        w.buf.extend_from_slice(b"PMX ");
        w.f32(2.0);
        w.u8(8);
        w.u8(1); // UTF-8
        w.u8(0); // extra vec4
        w.u8(2); // vertex index bytes
        w.u8(1); // texture index bytes
        w.u8(1); // material index bytes
        w.u8(1); // bone index bytes
        w.u8(1); // morph index bytes
        w.u8(1); // rigid body index bytes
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
        self.i32(i32::try_from(s.len()).expect("string len fits i32"));
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn sidx(&mut self, v: i8) {
        self.buf.push(v as u8);
    }
}

fn build_garter_skindent_pmx() -> Vec<u8> {
    let mut w = PmxBuf::new();
    w.text("G140Fixture");
    w.text("G140 Rigging Manifest Fixture");
    w.text("qa");
    w.text("Synthetic PMX fixture for garter-strap and skindentation manifest checks");

    // 4 vertices (BDEF1)
    w.i32(4);
    for pos in [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [1.0, 1.0, 2.0],
    ] {
        w.vec3(pos);
        w.vec3([0.0, 0.0, 1.0]);
        w.vec2([0.5, 0.5]);
        w.u8(0);
        w.sidx(0);
        w.f32(1.0);
    }

    // 2 triangles (6 indices)
    w.i32(6);
    for idx in [0u16, 1, 2, 2, 1, 3] {
        w.u16(idx);
    }

    // 1 texture
    w.i32(1);
    w.text("tex/hosiery.png");

    // 2 materials: garter/lace/skindentation hosiery + standard skirt
    w.i32(2);
    w.text("Stockings_Garter_Lace_Skindent");
    w.text("Stockings_Garter_Lace_Skindent_L");
    w.vec4([1.0, 1.0, 1.0, 0.92]);
    w.vec3([0.5, 0.5, 0.5]);
    w.f32(12.0);
    w.vec3([0.2, 0.2, 0.2]);
    w.u8(DrawFlags::NO_CULL);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.0);
    w.sidx(0);
    w.sidx(-1);
    w.u8(0);
    w.u8(1);
    w.u8(0);
    w.text("hosiery");
    w.i32(3);

    w.text("Skirt_Pleat");
    w.text("Skirt_Pleat");
    w.vec4([0.2, 0.3, 0.5, 1.0]);
    w.vec3([0.5, 0.5, 0.5]);
    w.f32(8.0);
    w.vec3([0.1, 0.1, 0.1]);
    w.u8(DrawFlags::NO_CULL);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.0);
    w.sidx(-1);
    w.sidx(-1);
    w.u8(0);
    w.u8(1);
    w.u8(0);
    w.text("skirt");
    w.i32(3);

    // 4 acyclic bones: Root, Hair_Bang_01, Garter_Strap_L, Bust_Jiggle_L
    w.i32(4);
    for (name, parent, pos) in [
        ("Root", -1i8, [0.0, 0.0, 0.0]),
        ("Hair_Bang_01", 0i8, [0.0, 1.5, 0.1]),
        ("Garter_Strap_L", 0i8, [-0.15, 0.65, 0.05]),
        ("Bust_Jiggle_L", 0i8, [-0.1, 1.2, 0.12]),
    ] {
        w.text(name);
        w.text(name);
        w.vec3(pos);
        w.sidx(parent);
        w.i32(0);
        w.u16(0x0002 | 0x0010);
        w.vec3([0.0, -0.05, 0.0]);
    }

    // 0 morphs, 1 display frame
    w.i32(0);
    w.i32(1);
    w.text("Root");
    w.text("Root");
    w.u8(1);
    w.i32(1);
    w.u8(0);
    w.sidx(0);

    // 3 rigid bodies (static root, dynamic hair, bone-aligned jiggle)
    w.i32(3);
    w.text("UpperBody_Collider");
    w.text("UpperBody_Collider");
    w.sidx(0);
    w.u8(0);
    w.u16(0x0001);
    w.u8(0);
    w.vec3([0.2, 0.0, 0.0]);
    w.vec3([0.0, 1.1, 0.0]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.0);
    w.f32(0.5);
    w.f32(0.5);
    w.f32(0.0);
    w.f32(0.5);
    w.u8(0);

    w.text("Hair_Chain_01");
    w.text("Hair_Chain_01");
    w.sidx(1);
    w.u8(1);
    w.u16(0x0002);
    w.u8(2);
    w.vec3([0.05, 0.25, 0.0]);
    w.vec3([0.0, 1.4, 0.1]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.4);
    w.f32(0.3);
    w.f32(0.3);
    w.f32(0.0);
    w.f32(0.4);
    w.u8(1);

    w.text("Bust_Jiggle_L");
    w.text("Bust_Jiggle_L");
    w.sidx(3);
    w.u8(2);
    w.u16(0x0004);
    w.u8(1);
    w.vec3([0.08, 0.08, 0.08]);
    w.vec3([-0.1, 1.2, 0.12]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.2);
    w.f32(0.4);
    w.f32(0.4);
    w.f32(0.05);
    w.f32(0.3);
    w.u8(2);

    // 2 6-DOF spring joints
    w.i32(2);
    for (name, rb_b, anchor) in [
        ("Hair_Spring_01", 1i8, [0.0, 1.45, 0.1]),
        ("Bust_Spring_L", 2i8, [-0.1, 1.2, 0.1]),
    ] {
        w.text(name);
        w.text(name);
        w.u8(0);
        w.sidx(0);
        w.sidx(rb_b);
        w.vec3(anchor);
        w.vec3([0.0, 0.0, 0.0]);
        w.vec3([-0.01, -0.01, -0.01]);
        w.vec3([0.01, 0.01, 0.01]);
        w.vec3([-0.2, -0.2, -0.2]);
        w.vec3([0.2, 0.2, 0.2]);
        w.vec3([10.0, 10.0, 10.0]);
        w.vec3([20.0, 20.0, 20.0]);
    }

    w.buf
}

fn write_qa_mirror(root: &Path) {
    let char_dir = root.join("hsr/chars/QaFixture");
    fs::create_dir_all(&char_dir).expect("create fixture dir");
    fs::write(char_dir.join("qa_fixture.pmx"), build_garter_skindent_pmx()).expect("write pmx");
    let catalog = json!([
        {
            "id": 9001,
            "name": "Qa Fixture",
            "weapon_type": "Nihility",
            "element": "Lightning",
            "gender": "Female",
            "rarity": 5,
            "directory": "hsr/chars/QaFixture",
            "image": "qa_fixture.png",
            "pmx": "qa_fixture.pmx"
        }
    ]);
    fs::write(
        root.join("hsr/hsr.json"),
        serde_json::to_vec_pretty(&catalog).expect("serialize catalog"),
    )
    .expect("write catalog");
}

#[test]
fn pmx_rigging_and_material_slot_limits_fail_closed() {
    assert_eq!(validate_pmx_mesh_counts_pure(4, 6), Ok(2));
    assert_eq!(
        validate_pmx_mesh_counts_pure(MAX_PMX_VERTICES + 1, 3),
        Err(PmxLimitBoundError::InvalidVertexCount {
            vertex_count: MAX_PMX_VERTICES + 1,
        })
    );
    assert_eq!(
        validate_pmx_mesh_counts_pure(4, MAX_PMX_INDICES + 3),
        Err(PmxLimitBoundError::InvalidIndexCount {
            index_count: MAX_PMX_INDICES + 3,
        })
    );
    assert_eq!(validate_triangle_index_pure(3, 4), Ok(3));
    assert_eq!(
        validate_triangle_index_pure(4, 4),
        Err(PmxLimitBoundError::VertexIndexOutOfRange {
            index: 4,
            vertex_count: 4,
        })
    );

    let rig_parents = [None, Some(0), Some(0), Some(2)];
    assert_eq!(validate_bone_hierarchy_acyclic_pure(&rig_parents), Ok(4));
    assert_eq!(validate_bone_parent_index_pure(3, Some(2), 4), Ok(()));
    assert_eq!(
        validate_bone_parent_index_pure(0, None, MAX_PMX_BONES + 1),
        Err(PmxLimitBoundError::BoneCapExceeded {
            bone_count: MAX_PMX_BONES + 1,
        })
    );
    let cycle = [Some(1), Some(2), Some(0)];
    assert!(matches!(
        validate_bone_hierarchy_acyclic_pure(&cycle),
        Err(PmxLimitBoundError::BoneParentCycle { .. })
    ));

    assert_eq!(
        validate_material_texture_table_pure(&[Some(0), None], 1),
        Ok(2)
    );
    assert_eq!(
        validate_material_texture_table_pure(&[Some(1)], 1),
        Err(PmxLimitBoundError::TextureSlotOutOfRange {
            slot: 1,
            texture_count: 1,
        })
    );
    let over_tex = [None; 1];
    assert_eq!(
        validate_material_texture_table_pure(&over_tex, MAX_PMX_TEXTURES + 1),
        Err(PmxLimitBoundError::TextureCapExceeded {
            texture_count: MAX_PMX_TEXTURES + 1,
        })
    );
    let over_mats = vec![None; MAX_PMX_MATERIALS as usize + 1];
    assert_eq!(
        validate_material_texture_table_pure(&over_mats, 1),
        Err(PmxLimitBoundError::MaterialCapExceeded {
            material_count: MAX_PMX_MATERIALS + 1,
        })
    );
}

#[test]
fn garter_strap_and_skindentation_manifest_extraction_verified() {
    let mirror = QaTempDir::new("inspect");
    write_qa_mirror(mirror.path());

    let scan = scan_catalog(mirror.path(), GameFilter::Hsr).expect("scan catalog");
    assert_eq!(scan.total_entries, 1);
    assert_eq!(scan.present_pmx, 1);

    let report = inspect_model("Qa Fixture", mirror.path()).expect("inspect model");
    assert!(report.extraction_counts.garter_strap_count >= 1);
    assert!(report.extraction_counts.skindentation_zone_count >= 1);
    assert!(report.extraction_counts.jiggle_group_count >= 1);
    assert!(report.extraction_counts.spring_chain_count >= 1);
    assert!(report.extraction_counts.collider_proxy_count >= 1);
    assert!(
        report
            .semantic_counts
            .materials
            .get("GarterStrap")
            .copied()
            .unwrap_or(0)
            >= 1
    );
    assert!(
        report
            .semantic_counts
            .materials
            .get("SkindentationZone")
            .copied()
            .unwrap_or(0)
            >= 1
    );
}

#[test]
fn bevy_blueprint_export_is_deterministic_and_excludes_raw_pmx() {
    let mirror = QaTempDir::new("export-src");
    let out_a = QaTempDir::new("export-a");
    let out_b = QaTempDir::new("export-b");
    write_qa_mirror(mirror.path());

    let exp_a = export_bevy_blueprint(
        "Qa Fixture",
        out_a.path(),
        mirror.path(),
        Handedness::BevyRh,
    )
    .expect("export a");
    let exp_b = export_bevy_blueprint(
        "Qa Fixture",
        out_b.path(),
        mirror.path(),
        Handedness::BevyRh,
    )
    .expect("export b");

    assert_eq!(exp_a.source_sha256, exp_b.source_sha256);
    assert_eq!(exp_a.blueprint_sha256, exp_b.blueprint_sha256);
    assert_eq!(exp_a.extraction_sha256, exp_b.extraction_sha256);
    assert_eq!(exp_a.vertex_count, 4);
    assert_eq!(exp_a.triangle_count, 2);
    assert_eq!(exp_a.bone_count, 4);
    assert_eq!(exp_a.joint_count, 2);
    assert!(exp_a.spring_chain_count >= 1);

    assert!(out_a.path().join(BEVY_BLUEPRINT_FILE).is_file());
    assert!(out_a.path().join(PHYSICS_EXTRACTION_FILE).is_file());
    assert!(out_a.path().join(MANIFEST_SHA256_FILE).is_file());
    assert!(!out_a.path().join("qa_fixture.pmx").exists());

    let manifest = fs::read_to_string(out_a.path().join(MANIFEST_SHA256_FILE)).expect("manifest");
    assert!(manifest.contains(&exp_a.blueprint_sha256));
    assert!(manifest.contains(&exp_a.extraction_sha256));
}
