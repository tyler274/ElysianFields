#![forbid(unsafe_code)]
//! G146.9 end-to-end offline QA tests for `ef-hoyo-import`:
//! - Temp catalog + synthetic PMX -> `scan_catalog` -> `inspect_model` -> `export_bevy_blueprint` -> `verify_mirror`
//! - `groom_hair` deterministic OBJ + JSON manifest + SHA-256 parity
//! - Path-traversal / percent-encoding / control / bidi rejection across APIs & MCP
//! - Pure-integer PMX mesh/bone/texture bounds enforcement

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_import::{
    BEVY_BLUEPRINT_FILE, GameFilter, GroomHairRequest, GroomPreset, Handedness, ImportError,
    MANIFEST_SHA256_FILE, MAX_PMX_BONES, MAX_PMX_VERTICES, PHYSICS_EXTRACTION_FILE,
    PmxLimitBoundError, export_bevy_blueprint, groom_hair, inspect_model,
    mcp::handle_jsonrpc_message, scan_catalog, validate_bone_hierarchy_acyclic_pure,
    validate_material_texture_table_pure, validate_pmx_mesh_counts_pure, verify_mirror,
};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ef_g146_import_{label}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp workspace");
        Self { root }
    }

    fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn minimal_valid_pmx() -> Vec<u8> {
    let mut b = Vec::new();
    let push_str = |buf: &mut Vec<u8>, s: &str| {
        buf.extend_from_slice(&(s.len() as i32).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    };
    b.extend_from_slice(b"PMX ");
    b.extend_from_slice(&2.0_f32.to_le_bytes());
    b.push(8);
    b.extend_from_slice(&[1, 0, 2, 1, 1, 1, 1, 1]); // utf8, 0 add uv, u16 vidx, i8 others
    push_str(&mut b, "Fixture");
    push_str(&mut b, "Fixture_EN");
    push_str(&mut b, "Synthetic offline fixture");
    push_str(&mut b, "Offline E2E");
    // 3 vertices
    b.extend_from_slice(&3_i32.to_le_bytes());
    for pos in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in pos {
            b.extend_from_slice(&c.to_le_bytes());
        }
        for c in [0.0_f32, 0.0, 1.0] {
            b.extend_from_slice(&c.to_le_bytes());
        }
        for c in [0.0_f32, 0.0] {
            b.extend_from_slice(&c.to_le_bytes());
        }
        b.push(0); // BDEF1
        b.push(0); // bone 0
        b.extend_from_slice(&1.0_f32.to_le_bytes());
    }
    // 3 indices
    b.extend_from_slice(&3_i32.to_le_bytes());
    for idx in [0_u16, 1, 2] {
        b.extend_from_slice(&idx.to_le_bytes());
    }
    // 1 texture
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "tex/stockings.png");
    // 1 material
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "Stockings_Garter");
    push_str(&mut b, "Stockings_Garter");
    for c in [1.0_f32, 1.0, 1.0, 0.9, 0.4, 0.4, 0.4, 12.0, 0.2, 0.2, 0.2] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0); // draw flags
    for c in [0.0_f32, 0.0, 0.0, 1.0, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0); // tex index
    b.push(0xff); // sphere tex none
    b.push(0); // sphere mode
    b.push(1); // internal toon
    b.push(0); // toon idx
    push_str(&mut b, "");
    b.extend_from_slice(&3_i32.to_le_bytes()); // surface count
    // 1 bone
    b.extend_from_slice(&1_i32.to_le_bytes());
    push_str(&mut b, "Root");
    push_str(&mut b, "Root");
    for c in [0.0_f32, 0.0, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    b.push(0xff); // no parent
    b.extend_from_slice(&0_i32.to_le_bytes());
    b.extend_from_slice(&0x001e_u16.to_le_bytes());
    for c in [0.0_f32, 1.0, 0.0] {
        b.extend_from_slice(&c.to_le_bytes());
    }
    // 0 morphs, 0 frames, 0 rigid bodies, 0 joints
    for _ in 0..4 {
        b.extend_from_slice(&0_i32.to_le_bytes());
    }
    b
}

#[test]
fn offline_pmx_to_blueprint_and_groom_pipeline_is_deterministic() {
    let ws = TempWorkspace::new("pipeline");
    let hsr_dir = ws.path().join("hsr");
    let model_dir = hsr_dir.join("kafka");
    fs::create_dir_all(&model_dir).expect("create model dir");
    fs::write(model_dir.join("kafka.pmx"), minimal_valid_pmx()).expect("write pmx");
    fs::write(
        hsr_dir.join("hsr.json"),
        r#"[{"id":1,"name":"Kafka","directory":"kafka","image":"kafka.png","pmx":"kafka.pmx"}]"#,
    )
    .expect("write hsr.json");

    let scan = scan_catalog(ws.path(), GameFilter::Hsr).expect("scan catalog");
    assert_eq!(scan.total_entries, 1);
    assert_eq!(scan.present_pmx, 1);

    let inspect = inspect_model("kafka", ws.path()).expect("inspect model");
    assert_eq!(inspect.summary.vertex_count, 3);
    assert_eq!(inspect.summary.bone_count, 1);

    let out_a = ws.path().join("out_a");
    let out_b = ws.path().join("out_b");
    let exp_a =
        export_bevy_blueprint("kafka", &out_a, ws.path(), Handedness::BevyRh).expect("export a");
    let exp_b =
        export_bevy_blueprint("kafka", &out_b, ws.path(), Handedness::BevyRh).expect("export b");
    assert_eq!(exp_a.blueprint_sha256, exp_b.blueprint_sha256);
    assert_eq!(exp_a.extraction_sha256, exp_b.extraction_sha256);
    assert!(out_a.join(BEVY_BLUEPRINT_FILE).is_file());
    assert!(out_a.join(PHYSICS_EXTRACTION_FILE).is_file());
    assert!(out_a.join(MANIFEST_SHA256_FILE).is_file());
    assert!(!out_a.join("kafka.pmx").exists());

    let verify = verify_mirror(ws.path(), None, true).expect("verify mirror");
    assert!(verify.ok);
    assert_eq!(verify.parsed_pmx_count, 1);

    let mut req_a = GroomHairRequest::new(ws.path().join("a.obj"), ws.path().join("a.json"));
    req_a.preset = GroomPreset::TwinTails;
    req_a.lod = 1;
    let mut req_b = GroomHairRequest::new(ws.path().join("b.obj"), ws.path().join("b.json"));
    req_b.preset = GroomPreset::TwinTails;
    req_b.lod = 1;
    let g_a = groom_hair(&req_a).expect("groom a");
    let g_b = groom_hair(&req_b).expect("groom b");
    assert_eq!(g_a.obj_sha256, g_b.obj_sha256);
    assert_eq!(g_a.json_sha256, g_b.json_sha256);
}

#[test]
fn rejection_of_traversal_encoding_control_bidi_and_bound_overflows() {
    let ws = TempWorkspace::new("reject");
    let hsr_dir = ws.path().join("hsr");
    fs::create_dir_all(&hsr_dir).expect("create hsr");
    fs::write(
        hsr_dir.join("hsr.json"),
        r#"[
            {"id":1,"name":"Trav","directory":"../etc","image":"x.png","pmx":"passwd"},
            {"id":2,"name":"Enc","directory":"a%252f..","image":"b%2f.png","pmx":"c%00.pmx"}
        ]"#,
    )
    .expect("write hsr.json");

    let scan = scan_catalog(ws.path(), GameFilter::Hsr).expect("scan bad catalog");
    assert_eq!(scan.present_pmx, 0);
    assert_eq!(scan.missing_pmx, 2);

    for bad in [
        "model\x07.pmx",
        "model\u{202E}xmp.pmx",
        "model\u{200B}.pmx",
        "model\u{FEFF}.pmx",
    ] {
        assert!(matches!(
            inspect_model(bad, ws.path()),
            Err(ImportError::ModelNotFound { .. })
        ));
        assert!(matches!(
            export_bevy_blueprint("x", Path::new(bad), ws.path(), Handedness::BevyRh),
            Err(ImportError::InvalidOutputDir(_))
        ));
        let mcp_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {
                "name": "hoyo_groom_hair",
                "arguments": { "out_obj": bad, "out_json": "ok.json" }
            }
        });
        let resp = handle_jsonrpc_message(&mcp_req.to_string()).expect("mcp resp");
        assert!(resp.is_ascii());
        let val: serde_json::Value = serde_json::from_str(&resp).expect("parse resp");
        assert_eq!(val["error"]["code"], serde_json::json!(-32602));
    }

    assert!(matches!(
        validate_pmx_mesh_counts_pure(MAX_PMX_VERTICES + 1, 3),
        Err(PmxLimitBoundError::InvalidVertexCount { .. })
    ));
    assert!(matches!(
        validate_bone_hierarchy_acyclic_pure(&[Some(1), Some(0)]),
        Err(PmxLimitBoundError::BoneParentCycle { .. })
    ));
    assert!(matches!(
        validate_bone_hierarchy_acyclic_pure(&vec![None; (MAX_PMX_BONES + 1) as usize]),
        Err(PmxLimitBoundError::BoneCapExceeded { .. })
    ));
    assert!(matches!(
        validate_material_texture_table_pure(&[Some(2)], 2),
        Err(PmxLimitBoundError::TextureSlotOutOfRange { .. })
    ));
}
