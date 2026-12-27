use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_hoyo_import::{GroomHairReport, mcp};
use serde_json::{Value, json};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-hoyo-groom-{label}-{pid}-{id}"));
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

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_ef-hoyo-import")
}

#[test]
fn cli_groom_hair_writes_deterministic_ascii_obj_and_json_lods() {
    let dir = TempDir::new("cli-lods");
    let mut tri_counts = Vec::new();
    let mut first_obj_sha = String::new();
    let mut first_json_sha = String::new();

    for lod in [0u8, 1, 2] {
        let obj = dir.path().join(format!("hair_lod{lod}.obj"));
        let json_path = dir.path().join(format!("hair_lod{lod}.json"));
        let output = Command::new(bin_path())
            .args([
                "groom-hair",
                "--out-obj",
                obj.to_str().expect("utf8 obj path"),
                "--out-json",
                json_path.to_str().expect("utf8 json path"),
                "--guide-count",
                "592",
                "--lod",
                &lod.to_string(),
                "--format",
                "json",
            ])
            .output()
            .expect("run groom-hair");

        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: GroomHairReport =
            serde_json::from_slice(&output.stdout).expect("parse GroomHairReport JSON");
        assert_eq!(report.guide_count, 592);
        assert_eq!(report.lod, format!("lod{lod}"));
        assert!(report.triangle_count > 0);
        assert!(report.vertex_count > 0);
        assert!(report.min_recorded_clearance >= 0.0);
        tri_counts.push(report.triangle_count);

        let obj_text = fs::read_to_string(&obj).expect("read obj");
        let manifest_text = fs::read_to_string(&json_path).expect("read json manifest");
        assert!(obj_text.is_ascii());
        assert!(manifest_text.is_ascii());
        assert!(obj_text.contains("v "));
        assert!(obj_text.contains("f "));

        if lod == 0 {
            first_obj_sha = report.obj_sha256;
            first_json_sha = report.json_sha256;
        }
    }

    assert!(tri_counts[0] >= tri_counts[1] && tri_counts[1] >= tri_counts[2]);

    // Repeat LOD 0 to verify byte-for-byte determinism.
    let obj_b = dir.path().join("hair_lod0_b.obj");
    let json_b = dir.path().join("hair_lod0_b.json");
    let repeat = Command::new(bin_path())
        .args([
            "groom-hair",
            "--out-obj",
            obj_b.to_str().expect("utf8 obj path"),
            "--out-json",
            json_b.to_str().expect("utf8 json path"),
            "--guide-count",
            "592",
            "--lod",
            "0",
            "--format",
            "json",
        ])
        .output()
        .expect("repeat groom-hair");
    assert!(repeat.status.success());
    let repeat_report: GroomHairReport =
        serde_json::from_slice(&repeat.stdout).expect("parse repeat report");
    assert_eq!(repeat_report.obj_sha256, first_obj_sha);
    assert_eq!(repeat_report.json_sha256, first_json_sha);
}

#[test]
fn cli_groom_hair_text_output_and_validation() {
    let dir = TempDir::new("cli-text");
    let obj = dir.path().join("nested").join("twin.obj");
    let json_path = dir.path().join("nested").join("twin.json");
    let ok_out = Command::new(bin_path())
        .args([
            "groom-hair",
            "--out-obj",
            obj.to_str().expect("utf8 obj"),
            "--out-json",
            json_path.to_str().expect("utf8 json"),
            "--preset",
            "twin-tails",
            "--guide-count",
            "580",
            "--lod",
            "1",
            "--format",
            "text",
        ])
        .output()
        .expect("run text groom-hair");
    assert!(ok_out.status.success());
    let stdout = String::from_utf8(ok_out.stdout).expect("utf8 stdout");
    assert!(stdout.is_ascii());
    assert!(stdout.contains("preset: twin-tails"));
    assert!(stdout.contains("lod: lod1"));
    assert!(stdout.contains("master=580"));

    // Invalid guide count fails closed.
    let bad_out = Command::new(bin_path())
        .args([
            "groom-hair",
            "--out-obj",
            obj.to_str().expect("utf8 obj"),
            "--out-json",
            json_path.to_str().expect("utf8 json"),
            "--guide-count",
            "12",
        ])
        .output()
        .expect("run invalid groom-hair");
    assert!(!bad_out.status.success());
}

#[test]
fn mcp_advertises_and_runs_hoyo_groom_hair() {
    let tools = mcp::list_tool_definitions();
    assert!(
        tools
            .iter()
            .any(|t| t.get("name").and_then(Value::as_str) == Some("hoyo_groom_hair")),
        "missing hoyo_groom_hair tool definition"
    );

    let dir = TempDir::new("mcp-groom");
    let obj = dir.path().join("mcp.obj");
    let json_path = dir.path().join("mcp.json");
    let req = json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "hoyo_groom_hair",
            "arguments": {
                "out_obj": obj.to_str().expect("utf8"),
                "out_json": json_path.to_str().expect("utf8"),
                "guide_count": 592,
                "lod": 2,
                "preset": "braided"
            }
        }
    })
    .to_string();

    let resp_line = mcp::handle_jsonrpc_message(&req).expect("response line");
    let resp: Value = serde_json::from_str(&resp_line).expect("parse response");
    assert_eq!(resp["result"]["isError"], Value::Bool(false));
    let payload_text = resp["result"]["content"][0]["text"]
        .as_str()
        .expect("text payload");
    let report: GroomHairReport =
        serde_json::from_str(payload_text).expect("parse GroomHairReport from MCP");
    assert_eq!(report.guide_count, 592);
    assert_eq!(report.lod, "lod2");
    assert_eq!(report.preset, "braided");
    assert!(report.tie_group_count >= 1);
    assert!(obj.is_file());
    assert!(json_path.is_file());
}

#[test]
fn optional_live_mirror_scan_if_env_var_set() {
    let Some(root_os) = std::env::var_os("HOYOVERSE_MODEL_MIRROR") else {
        return;
    };
    let root = PathBuf::from(root_os);
    if !root.is_dir() {
        return;
    }
    let output = Command::new(bin_path())
        .args([
            "scan",
            "--mirror-root",
            root.to_str().expect("utf8 mirror path"),
            "--format",
            "json",
        ])
        .output()
        .expect("run live scan");
    assert!(output.status.success());
    let val: Value = serde_json::from_slice(&output.stdout).expect("parse scan JSON");
    assert!(val["total_entries"].as_u64().unwrap_or(0) > 0);
}
