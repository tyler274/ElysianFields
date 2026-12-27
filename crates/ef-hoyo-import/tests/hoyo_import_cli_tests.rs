use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_import::{
    BEVY_BLUEPRINT_FILE, ExportReport, InspectReport, MANIFEST_SHA256_FILE,
    PHYSICS_EXTRACTION_FILE, ScanReport, VerifyMirrorReport,
};
use ef_hoyo_model_catalog::{DEFAULT_MIRROR_ROOT, DrawFlags, sha256_bytes};
use serde_json::{Value, json};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-hoyo-import-{label}-{pid}-{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct PmxWriter {
    buf: Vec<u8>,
}

impl PmxWriter {
    fn new(version: f32) -> Self {
        let mut w = Self { buf: Vec::new() };
        w.buf.extend_from_slice(b"PMX ");
        w.f32(version);
        w.u8(8); // globals length
        w.u8(1); // UTF-8
        w.u8(0); // additional vec4 count
        w.u8(2); // vertex index size
        w.u8(1); // texture index size
        w.u8(1); // material index size
        w.u8(1); // bone index size
        w.u8(1); // morph index size
        w.u8(1); // rigid body index size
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
        self.i32(s.len() as i32);
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn sidx(&mut self, v: i8) {
        self.buf.push(v as u8);
    }
}

/// Builds a valid PMX 2.0 fixture containing materials, bones, rigid bodies,
/// and 6-DOF spring joints covering all 8 primary semantic tags.
fn build_fixture_pmx() -> Vec<u8> {
    let mut w = PmxWriter::new(2.0);

    // Model header metadata (includes CJK name to test pure-ASCII text escaping)
    w.text("\u{661f}\u{7a79}\u{30c6}\u{30b9}\u{30c8}");
    w.text("Synthetic Importer Fixture");
    w.text("test");
    w.text("Synthetic PMX fixture for ef-hoyo-import");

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
        w.u8(0); // BDEF1
        w.sidx(0);
        w.f32(1.0);
    }

    // 3 triangles (9 indices)
    w.i32(9);
    for idx in [0u16, 1, 2, 2, 1, 3, 0, 2, 3] {
        w.u16(idx);
    }

    // 1 texture
    w.i32(1);
    w.text("tex/stockings.png");

    // 3 materials covering HosieryStockings, GarterStrap, LaceTrim,
    // SkindentationZone, SkirtCloth, and AbyssalVoid
    w.i32(3);

    // Mat 0: Stockings + Garter + Lace + Skindentation
    w.text("\u{9ed1}\u{4e1d}\u{857e}\u{4e1d}");
    w.text("Stockings_Garter_Lace_Skindent_L");
    w.vec4([1.0, 1.0, 1.0, 0.9]);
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

    // Mat 1: Skirt cloth
    w.text("\u{88d9}");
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

    // Mat 2: Abyssal void
    w.text("\u{6df1}\u{6e0a}");
    w.text("Abyssal_Void");
    w.vec4([0.05, 0.0, 0.1, 1.0]);
    w.vec3([0.5, 0.5, 0.8]);
    w.f32(20.0);
    w.vec3([0.0, 0.0, 0.1]);
    w.u8(DrawFlags::GROUND_SHADOW);
    w.vec4([0.0, 0.0, 0.0, 1.0]);
    w.f32(0.0);
    w.sidx(-1);
    w.sidx(-1);
    w.u8(0);
    w.u8(1);
    w.u8(0);
    w.text("void");
    w.i32(3);

    // 4 bones: Root, Hair chain, Garter strap L, Bust jiggle L
    w.i32(4);

    // Bone 0: Root
    w.text("Root");
    w.text("Root");
    w.vec3([0.0, 0.0, 0.0]);
    w.sidx(-1);
    w.i32(0);
    w.u16(0x0002 | 0x0004 | 0x0008 | 0x0010);
    w.vec3([0.0, 1.0, 0.0]);

    // Bone 1: Hair
    w.text("\u{524d}\u{9aea}");
    w.text("Hair_Bang_01");
    w.vec3([0.0, 1.5, 0.1]);
    w.sidx(0);
    w.i32(0);
    w.u16(0x0002 | 0x0010);
    w.vec3([0.0, -0.2, 0.0]);

    // Bone 2: Garter strap
    w.text("\u{5de6}\u{817f}\u{73af}");
    w.text("Garter_Strap_L");
    w.vec3([-0.15, 0.65, 0.05]);
    w.sidx(0);
    w.i32(0);
    w.u16(0x0002 | 0x0010);
    w.vec3([0.0, -0.05, 0.0]);

    // Bone 3: Bust jiggle
    w.text("\u{5de6}\u{80f8}");
    w.text("Bust_Jiggle_L");
    w.vec3([-0.1, 1.2, 0.12]);
    w.sidx(0);
    w.i32(0);
    w.u16(0x0002 | 0x0010);
    w.vec3([0.0, 0.0, 0.1]);

    // 1 morph
    w.i32(1);
    w.text("Blink");
    w.text("Blink");
    w.u8(2);
    w.u8(1); // vertex
    w.i32(1);
    w.u16(0);
    w.vec3([0.0, -0.01, 0.0]);

    // 1 display frame
    w.i32(1);
    w.text("Root");
    w.text("Root");
    w.u8(1);
    w.i32(1);
    w.u8(0);
    w.sidx(0);

    // 3 rigid bodies: static root sphere, dynamic hair capsule, bone-aligned bust box
    w.i32(3);

    // rb0: static
    w.text("UpperBody");
    w.text("UpperBody_Collider");
    w.sidx(0);
    w.u8(0);
    w.u16(0x0001);
    w.u8(0); // Sphere
    w.vec3([0.2, 0.0, 0.0]);
    w.vec3([0.0, 1.1, 0.0]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.0);
    w.f32(0.5);
    w.f32(0.5);
    w.f32(0.0);
    w.f32(0.5);
    w.u8(0); // Static

    // rb1: dynamic hair
    w.text("Hair_Chain_01");
    w.text("Hair_Chain_01");
    w.sidx(1);
    w.u8(1);
    w.u16(0x0002);
    w.u8(2); // Capsule
    w.vec3([0.05, 0.25, 0.0]);
    w.vec3([0.0, 1.4, 0.1]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.4);
    w.f32(0.3);
    w.f32(0.3);
    w.f32(0.0);
    w.f32(0.4);
    w.u8(1); // Dynamic

    // rb2: bone-aligned bust jiggle
    w.text("Bust_Jiggle_L");
    w.text("Bust_Jiggle_L");
    w.sidx(3);
    w.u8(2);
    w.u16(0x0004);
    w.u8(1); // Box
    w.vec3([0.08, 0.08, 0.08]);
    w.vec3([-0.1, 1.2, 0.12]);
    w.vec3([0.0, 0.0, 0.0]);
    w.f32(0.2);
    w.f32(0.4);
    w.f32(0.4);
    w.f32(0.05);
    w.f32(0.3);
    w.u8(2); // BoneAligned

    // 2 6-DOF spring joints
    w.i32(2);
    for (name, rb_b, anchor) in [
        ("Hair_Spring_01", 1i8, [0.0, 1.45, 0.1]),
        ("Bust_Spring_L", 2i8, [-0.1, 1.2, 0.1]),
    ] {
        w.text(name);
        w.text(name);
        w.u8(0); // Spring6Dof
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

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_ef-hoyo-import")
}

fn create_synthetic_mirror(root: &Path, corrupt_second: bool) {
    let hsr_dir = root.join("hsr");
    let present_dir = hsr_dir.join("chars/Fixture");
    fs::create_dir_all(&present_dir).expect("create fixture char dir");
    fs::write(present_dir.join("fixture.pmx"), build_fixture_pmx()).expect("write fixture pmx");

    if corrupt_second {
        let bad_dir = hsr_dir.join("chars/Broken");
        fs::create_dir_all(&bad_dir).expect("create broken char dir");
        fs::write(bad_dir.join("broken.pmx"), b"NOT_A_PMX").expect("write broken pmx");
    }

    let catalog = if corrupt_second {
        json!([
            {
                "id": 1001,
                "name": "Fixture Hero",
                "weapon_type": "Nihility",
                "element": "Lightning",
                "gender": "Female",
                "rarity": 5,
                "directory": "hsr/chars/Fixture",
                "image": "fixture.png",
                "pmx": "fixture.pmx"
            },
            {
                "id": 1002,
                "name": "Broken Hero",
                "weapon_type": "Harmony",
                "element": "Ice",
                "gender": "Female",
                "rarity": 5,
                "directory": "hsr/chars/Broken",
                "image": "broken.png",
                "pmx": "broken.pmx"
            }
        ])
    } else {
        json!([
            {
                "id": 1001,
                "name": "Fixture Hero",
                "weapon_type": "Nihility",
                "element": "Lightning",
                "gender": "Female",
                "rarity": 5,
                "directory": "hsr/chars/Fixture",
                "image": "fixture.png",
                "pmx": "fixture.pmx"
            },
            {
                "id": 1002,
                "name": "Missing Hero",
                "weapon_type": "Harmony",
                "element": "Ice",
                "gender": "Female",
                "rarity": 5,
                "directory": "hsr/chars/Missing",
                "image": "missing.png",
                "pmx": "missing.pmx"
            }
        ])
    };
    fs::write(
        hsr_dir.join("hsr.json"),
        serde_json::to_vec_pretty(&catalog).expect("serialize catalog"),
    )
    .expect("write hsr.json");
}

#[test]
fn cli_inspect_and_export_bevy_synthetic_fixture() {
    let tmp = TempDir::new("synth-cli");
    let pmx_path = tmp.path().join("fixture.pmx");
    fs::write(&pmx_path, build_fixture_pmx()).expect("write pmx");

    // Inspect text mode (must be strictly pure ASCII)
    let text_out = Command::new(bin_path())
        .args(["inspect", pmx_path.to_str().expect("utf8 path")])
        .output()
        .expect("run inspect text");
    assert!(
        text_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&text_out.stderr)
    );
    let stdout = String::from_utf8(text_out.stdout).expect("utf8 stdout");
    assert!(stdout.is_ascii(), "inspect text output must be pure ASCII");
    for needle in [
        "vertices=4",
        "triangles=3",
        "materials=3",
        "bones=4",
        "morphs=1",
        "rigid_bodies=3",
        "joints_6dof_spring=2",
        "HosieryStockings",
        "GarterStrap",
        "LaceTrim",
        "SkindentationZone",
        "SoftTissueJiggle",
        "HairChain",
        "SkirtCloth",
        "AbyssalVoid",
        "rig_physics_extraction:",
    ] {
        assert!(stdout.contains(needle), "missing '{needle}' in:\n{stdout}");
    }

    // Inspect JSON mode
    let json_out = Command::new(bin_path())
        .args([
            "inspect",
            pmx_path.to_str().expect("utf8 path"),
            "--format",
            "json",
        ])
        .output()
        .expect("run inspect json");
    assert!(json_out.status.success());
    let report: InspectReport =
        serde_json::from_slice(&json_out.stdout).expect("parse InspectReport");
    assert_eq!(report.summary.vertex_count, 4);
    assert_eq!(report.summary.joint_count, 2);
    assert_eq!(report.extraction.spring_chains.len(), 2);
    assert_eq!(report.extraction.abyssal_void_materials, vec![2]);
    assert_eq!(
        report.semantic_counts.materials.get("HosieryStockings"),
        Some(&1)
    );
    assert_eq!(
        report.semantic_counts.bones.get("SoftTissueJiggle"),
        Some(&1)
    );

    // Export Bevy RH twice and verify determinism + zero copied binaries
    let out_a = tmp.path().join("export_a");
    let out_b = tmp.path().join("export_b");
    let exp_a = Command::new(bin_path())
        .args([
            "export-bevy",
            pmx_path.to_str().expect("utf8 path"),
            "--out",
            out_a.to_str().expect("utf8 out"),
            "--handedness",
            "bevy-rh",
            "--format",
            "json",
        ])
        .output()
        .expect("run export-bevy a");
    assert!(
        exp_a.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&exp_a.stderr)
    );
    let exp_report: ExportReport =
        serde_json::from_slice(&exp_a.stdout).expect("parse ExportReport");
    assert_eq!(exp_report.handedness, "bevy-rh");

    let exp_b = Command::new(bin_path())
        .args([
            "export-bevy",
            pmx_path.to_str().expect("utf8 path"),
            "--out",
            out_b.to_str().expect("utf8 out"),
            "--handedness",
            "bevy-rh",
        ])
        .output()
        .expect("run export-bevy b");
    assert!(exp_b.status.success());

    let files: Vec<String> = fs::read_dir(&out_a)
        .expect("read export_a")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    for forbidden in [".pmx", ".png", ".jpg", ".tga", ".bmp", ".dds"] {
        assert!(
            files
                .iter()
                .all(|name| !name.to_ascii_lowercase().ends_with(forbidden)),
            "export dir must never contain {forbidden} files: {files:?}"
        );
    }

    for fname in [
        BEVY_BLUEPRINT_FILE,
        PHYSICS_EXTRACTION_FILE,
        MANIFEST_SHA256_FILE,
    ] {
        let a = fs::read(out_a.join(fname)).expect("read a");
        let b = fs::read(out_b.join(fname)).expect("read b");
        assert_eq!(a, b, "export output {fname} must be deterministic");
    }

    let manifest = fs::read_to_string(out_a.join(MANIFEST_SHA256_FILE)).expect("read manifest");
    assert!(manifest.is_ascii());
    let bp_sha = sha256_bytes(&fs::read(out_a.join(BEVY_BLUEPRINT_FILE)).expect("read bp"));
    let ex_sha = sha256_bytes(&fs::read(out_a.join(PHYSICS_EXTRACTION_FILE)).expect("read ex"));
    assert_eq!(
        manifest,
        format!("{bp_sha}  {BEVY_BLUEPRINT_FILE}\n{ex_sha}  {PHYSICS_EXTRACTION_FILE}\n")
    );
}

#[test]
fn cli_scan_and_verify_mirror_fail_closed_behavior() {
    let tmp = TempDir::new("verify-mirror");
    let missing = tmp.path().join("does-not-exist");

    // Missing mirror root must fail closed
    let missing_out = Command::new(bin_path())
        .args(["verify-mirror", "--mirror-root", missing.to_str().unwrap()])
        .output()
        .expect("run verify-mirror missing");
    assert!(
        !missing_out.status.success(),
        "verify-mirror must fail on missing root"
    );

    // Empty mirror root (zero catalog JSONs) must fail closed
    let empty_root = tmp.path().join("empty");
    fs::create_dir_all(&empty_root).expect("create empty root");
    let empty_out = Command::new(bin_path())
        .args([
            "verify-mirror",
            "--mirror-root",
            empty_root.to_str().unwrap(),
        ])
        .output()
        .expect("run verify-mirror empty");
    assert!(
        !empty_out.status.success(),
        "verify-mirror must fail when no catalogs exist"
    );

    // Synthetic mirror with one valid entry and one missing entry
    let mirror = tmp.path().join("mirror");
    create_synthetic_mirror(&mirror, false);

    let scan_out = Command::new(bin_path())
        .args([
            "scan",
            "--mirror-root",
            mirror.to_str().unwrap(),
            "--game",
            "hsr",
            "--format",
            "json",
        ])
        .output()
        .expect("run scan");
    assert!(scan_out.status.success());
    let scan: ScanReport = serde_json::from_slice(&scan_out.stdout).expect("parse ScanReport");
    assert_eq!(scan.total_entries, 2);
    assert_eq!(scan.present_pmx, 1);
    assert_eq!(scan.missing_pmx, 1);
    assert_eq!(scan.missing_entries.len(), 1);
    assert_eq!(scan.missing_entries[0].slug, "missinghero");

    // verify-mirror with --limit 1 audits only the valid first entry
    let ok_verify = Command::new(bin_path())
        .args([
            "verify-mirror",
            "--mirror-root",
            mirror.to_str().unwrap(),
            "--limit",
            "1",
            "--parse-pmx",
            "--format",
            "json",
        ])
        .output()
        .expect("run verify-mirror limit 1");
    assert!(ok_verify.status.success());
    let report: VerifyMirrorReport =
        serde_json::from_slice(&ok_verify.stdout).expect("parse VerifyMirrorReport");
    assert!(report.ok);
    assert_eq!(report.audited_entries, 1);
    assert_eq!(report.verified_pmx_count, 1);
    assert_eq!(report.parsed_pmx_count, 1);

    // Corrupt PMX fails closed when --parse-pmx is enabled
    let bad_mirror = tmp.path().join("bad-mirror");
    create_synthetic_mirror(&bad_mirror, true);
    let bad_verify = Command::new(bin_path())
        .args([
            "verify-mirror",
            "--mirror-root",
            bad_mirror.to_str().unwrap(),
            "--parse-pmx",
            "--format",
            "json",
        ])
        .output()
        .expect("run verify-mirror corrupt");
    assert!(!bad_verify.status.success());
    let bad_report: VerifyMirrorReport =
        serde_json::from_slice(&bad_verify.stdout).expect("parse bad VerifyMirrorReport");
    assert!(!bad_report.ok);
    assert_eq!(bad_report.parsed_pmx_count, 1);
    assert_eq!(bad_report.failed_count, 1);
}

#[test]
fn mcp_stdio_roundtrip_all_four_tools() {
    let tmp = TempDir::new("mcp-roundtrip");
    let mirror = tmp.path().join("mirror");
    create_synthetic_mirror(&mirror, false);
    let export_dir = tmp.path().join("mcp-export");
    let pmx_path = mirror.join("hsr/chars/Fixture/fixture.pmx");

    let requests = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {}
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "ping"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/list"
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "hoyo_scan_catalog",
                "arguments": {
                    "mirror_root": mirror.to_str().unwrap(),
                    "game": "hsr"
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "hoyo_inspect_model",
                "arguments": {
                    "target": pmx_path.to_str().unwrap()
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "hoyo_export_bevy_blueprint",
                "arguments": {
                    "target": "fixturehero",
                    "out_dir": export_dir.to_str().unwrap(),
                    "mirror_root": mirror.to_str().unwrap(),
                    "handedness": "pmx-lh"
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "hoyo_verify_mirror",
                "arguments": {
                    "mirror_root": mirror.to_str().unwrap(),
                    "limit": 1,
                    "parse_pmx": true
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": {
                "name": "nonexistent_tool",
                "arguments": {}
            }
        }),
    ];

    let mut payload = String::new();
    for req in &requests {
        payload.push_str(&req.to_string());
        payload.push('\n');
    }
    payload.push_str("{invalid json\n");

    let mut child = Command::new(bin_path())
        .arg("mcp-stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp-stdio");

    {
        let stdin = child.stdin.as_mut().expect("stdin pipe");
        stdin.write_all(payload.as_bytes()).expect("write requests");
    }
    let output = child.wait_with_output().expect("wait mcp-stdio");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .expect("utf8 stdout")
        .lines()
        .map(|l| serde_json::from_str(l).expect("parse jsonrpc line"))
        .collect();
    // 10 input lines - 1 notification = 9 responses
    assert_eq!(lines.len(), 9);

    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "ef-hoyo-import");

    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["result"], json!({}));

    assert_eq!(lines[2]["id"], 3);
    let tool_names: Vec<&str> = lines[2]["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("tool name"))
        .collect();
    assert_eq!(
        tool_names,
        vec![
            "hoyo_scan_catalog",
            "hoyo_inspect_model",
            "hoyo_export_bevy_blueprint",
            "hoyo_verify_mirror",
            "hoyo_groom_hair",
        ]
    );

    // hoyo_scan_catalog
    assert_eq!(lines[3]["result"]["isError"], false);
    let scan: ScanReport = serde_json::from_str(
        lines[3]["result"]["content"][0]["text"]
            .as_str()
            .expect("scan text"),
    )
    .expect("parse scan json");
    assert_eq!(scan.present_pmx, 1);
    assert_eq!(scan.missing_pmx, 1);

    // hoyo_inspect_model
    assert_eq!(lines[4]["result"]["isError"], false);
    let inspect: InspectReport = serde_json::from_str(
        lines[4]["result"]["content"][0]["text"]
            .as_str()
            .expect("inspect text"),
    )
    .expect("parse inspect json");
    assert_eq!(inspect.summary.vertex_count, 4);
    assert_eq!(inspect.extraction.spring_chains.len(), 2);

    // hoyo_export_bevy_blueprint
    assert_eq!(lines[5]["result"]["isError"], false);
    let export: ExportReport = serde_json::from_str(
        lines[5]["result"]["content"][0]["text"]
            .as_str()
            .expect("export text"),
    )
    .expect("parse export json");
    assert_eq!(export.handedness, "pmx-lh");
    assert!(export_dir.join(BEVY_BLUEPRINT_FILE).is_file());
    assert!(export_dir.join(PHYSICS_EXTRACTION_FILE).is_file());
    assert!(export_dir.join(MANIFEST_SHA256_FILE).is_file());

    // hoyo_verify_mirror
    assert_eq!(lines[6]["result"]["isError"], false);
    let verify: VerifyMirrorReport = serde_json::from_str(
        lines[6]["result"]["content"][0]["text"]
            .as_str()
            .expect("verify text"),
    )
    .expect("parse verify json");
    assert!(verify.ok);
    assert_eq!(verify.parsed_pmx_count, 1);

    // Unknown tool -> -32601
    assert_eq!(lines[7]["error"]["code"], -32601);

    // Parse error -> -32700
    assert_eq!(lines[8]["error"]["code"], -32700);
}

#[test]
fn opportunistic_live_offline_mirror_cli_tests() {
    let mirror = Path::new(DEFAULT_MIRROR_ROOT);
    if !mirror.join("hsr/hsr.json").is_file() {
        eprintln!(
            "skipping live mirror test: {} not present",
            mirror.display()
        );
        return;
    }

    // 1. scan
    let scan_out = Command::new(bin_path())
        .args([
            "scan",
            "--mirror-root",
            DEFAULT_MIRROR_ROOT,
            "--format",
            "json",
        ])
        .output()
        .expect("run live scan");
    assert!(
        scan_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&scan_out.stderr)
    );
    let scan: ScanReport = serde_json::from_slice(&scan_out.stdout).expect("parse live scan");
    assert!(scan.present_pmx >= 1, "expected at least one present PMX");

    // 2. inspect escoffier, skirk, kafka
    for slug in ["escoffier", "skirk", "kafka"] {
        let out_text = Command::new(bin_path())
            .args(["inspect", slug, "--mirror-root", DEFAULT_MIRROR_ROOT])
            .output()
            .expect("run live inspect text");
        assert!(
            out_text.status.success(),
            "inspect {slug} failed: {}",
            String::from_utf8_lossy(&out_text.stderr)
        );
        let text = String::from_utf8(out_text.stdout).expect("utf8 stdout");
        assert!(text.is_ascii(), "inspect {slug} text must be pure ASCII");

        let out_json = Command::new(bin_path())
            .args([
                "inspect",
                slug,
                "--mirror-root",
                DEFAULT_MIRROR_ROOT,
                "--format",
                "json",
            ])
            .output()
            .expect("run live inspect json");
        assert!(out_json.status.success());
        let report: InspectReport =
            serde_json::from_slice(&out_json.stdout).expect("parse live InspectReport");
        assert!(
            report.summary.vertex_count > 0,
            "{slug} should have vertices"
        );
        assert!(report.summary.bone_count > 0, "{slug} should have bones");
        assert!(
            report.summary.material_count > 0,
            "{slug} should have materials"
        );
    }

    // 3. export-bevy escoffier to temp dir (zero copied binaries)
    let tmp = TempDir::new("live-export");
    let exp_out = Command::new(bin_path())
        .args([
            "export-bevy",
            "escoffier",
            "--mirror-root",
            DEFAULT_MIRROR_ROOT,
            "--out",
            tmp.path().to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run live export-bevy");
    assert!(
        exp_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&exp_out.stderr)
    );
    let exp: ExportReport = serde_json::from_slice(&exp_out.stdout).expect("parse live export");
    assert!(exp.vertex_count > 0);
    assert!(tmp.path().join(BEVY_BLUEPRINT_FILE).is_file());
    assert!(tmp.path().join(PHYSICS_EXTRACTION_FILE).is_file());
    assert!(tmp.path().join(MANIFEST_SHA256_FILE).is_file());

    let exported_files: Vec<String> = fs::read_dir(tmp.path())
        .expect("read live export dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        exported_files.len(),
        3,
        "only blueprint, extraction, and manifest expected: {exported_files:?}"
    );

    // 4. verify-mirror bounded live check
    let ver_out = Command::new(bin_path())
        .args([
            "verify-mirror",
            "--mirror-root",
            DEFAULT_MIRROR_ROOT,
            "--limit",
            "3",
            "--parse-pmx",
            "--format",
            "json",
        ])
        .output()
        .expect("run live verify-mirror");
    assert!(
        ver_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&ver_out.stderr)
    );
    let ver: VerifyMirrorReport =
        serde_json::from_slice(&ver_out.stdout).expect("parse live verify");
    assert!(ver.ok);
    assert_eq!(ver.audited_entries, 3);
    assert_eq!(ver.parsed_pmx_count, 3);
}
