//! Integration tests for `ef-gemology-catalog` CLI, stdio MCP server,
//! built-in 12-cut catalog, SHA-256 deduplication, and orthographic PMX bust
//! depth-buffer projection into `bevy_gemcut_core::intaglio::ReliefHeightfield`.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy_gemcut_core::PresetCut;
use bevy_gemcut_core::format::{serialize_gcs, serialize_gem_binary};
use bevy_gemcut_core::intaglio::{CarvingFinish, IntaglioMode};
use ef_gemology_catalog::{
    CatalogManifest, DesignFormat, IngestMetadata, IntaglioProjectionAxis,
    IntaglioProjectionConfig, build_reference_catalog, project_pmx_file_to_heightfield,
    project_triangles_to_heightfield, sample_intaglio_preview_metrics,
};
use serde_json::{Value, json};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = env::temp_dir().join(format!("{prefix}_{}_{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ef-gemology-cli")
}

/// Builds a minimal valid PMX 2.0 binary representing a layered front-facing
/// bust mesh (head sphere patch + wider shoulders + protruding nose peak).
fn build_synthetic_bust_pmx_bytes() -> Vec<u8> {
    let (verts, indices) = build_synthetic_bust_geometry();
    let mut out = Vec::new();
    // Magic + version 2.0
    out.extend_from_slice(b"PMX ");
    out.extend_from_slice(&2.0_f32.to_le_bytes());
    // Globals count = 8: UTF-8 (1), extra vec4=0, idx sizes=4,1,1,1,1,1
    out.push(8);
    out.extend_from_slice(&[1, 0, 4, 1, 1, 1, 1, 1]);

    // Model name, name_en, comment, comment_en (length-prefixed UTF-8 strings)
    for s in ["synthetic_bust", "Synthetic Bust", "test", "test"] {
        let b = s.as_bytes();
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    }

    // Vertices
    out.extend_from_slice(&(verts.len() as u32).to_le_bytes());
    for pos in &verts {
        for c in pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        // normal (0, 0, 1)
        out.extend_from_slice(&0.0_f32.to_le_bytes());
        out.extend_from_slice(&0.0_f32.to_le_bytes());
        out.extend_from_slice(&1.0_f32.to_le_bytes());
        // uv (0.5, 0.5)
        out.extend_from_slice(&0.5_f32.to_le_bytes());
        out.extend_from_slice(&0.5_f32.to_le_bytes());
        // weight deform: BDEF1 (0), bone index size 1 => 0u8
        out.push(0);
        out.push(0);
        // edge_scale
        out.extend_from_slice(&1.0_f32.to_le_bytes());
    }

    // Indices (vertex_index_size = 4 => u32 LE)
    out.extend_from_slice(&(indices.len() as u32).to_le_bytes());
    for idx in &indices {
        out.extend_from_slice(&idx.to_le_bytes());
    }

    // Trailing table counts: textures, materials, bones, morphs, frames, rigid_bodies, joints
    for _ in 0..7 {
        out.extend_from_slice(&0_u32.to_le_bytes());
    }
    out
}

fn build_synthetic_bust_geometry() -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Helper: append a 4-vertex quad with front +Z normal.
    let mut push_pyramid = |cx: f32, cy: f32, rx: f32, ry: f32, base_z: f32, peak_z: f32| {
        let base = verts.len() as u32;
        verts.push([cx - rx, cy - ry, base_z]); // 0 BL
        verts.push([cx + rx, cy - ry, base_z]); // 1 BR
        verts.push([cx + rx, cy + ry, base_z]); // 2 TR
        verts.push([cx - rx, cy + ry, base_z]); // 3 TL
        verts.push([cx, cy, peak_z]); // 4 APEX
        indices.extend_from_slice(&[
            base,
            base + 1,
            base + 4,
            base + 1,
            base + 2,
            base + 4,
            base + 2,
            base + 3,
            base + 4,
            base + 3,
            base,
            base + 4,
        ]);
    };

    // Lower torso placeholder (y: 0.0..=1.0) so bust_top_fraction can isolate head+shoulders.
    push_pyramid(0.0, 0.5, 0.35, 0.5, 0.0, 0.20);
    // Shoulders (y: 1.0..=1.35)
    push_pyramid(0.0, 1.18, 0.42, 0.17, 0.0, 0.30);
    // Head (y: 1.35..=1.80)
    push_pyramid(0.0, 1.57, 0.22, 0.22, 0.08, 0.55);
    // Nose / brow ridge protruding closest to +Z camera
    push_pyramid(0.0, 1.58, 0.06, 0.08, 0.38, 0.72);

    (verts, indices)
}

#[test]
fn reference_catalog_contains_all_12_cuts_and_deduplicates_sha256() {
    let mut catalog = build_reference_catalog().expect("build reference catalog");
    assert_eq!(catalog.records.len(), PresetCut::ALL.len());
    assert_eq!(catalog.records.len(), 12);

    for rec in &catalog.records {
        assert_eq!(rec.sha256.len(), 64);
        assert!(!rec.license.is_empty());
        assert!(!rec.attribution.is_empty());
        assert!(!rec.author.is_empty());
        assert!(rec.gear > 0);
        assert!(rec.symmetry_fold > 0);
        assert!(rec.refractive_index >= 1.0);
        assert!(rec.facet_count >= 4);
        assert!((0.0..=1.0).contains(&rec.optics.iso));
        assert!((0.0..=1.0).contains(&rec.optics.cos));
        assert!((0.0..=1.0).contains(&rec.optics.fire));
        assert!((0.0..=1.0).contains(&rec.optics.scint));
        assert!((0.0..=1.0).contains(&rec.optics.window));
        assert!(rec.id.is_ascii());
        assert!(rec.title.is_ascii());
    }

    // Re-ingesting identical .asc bytes must deduplicate by SHA-256.
    let rb = PresetCut::RoundBrilliant;
    let (_, inserted) = catalog
        .ingest_bytes(
            rb.to_asc().as_bytes(),
            DesignFormat::Asc,
            IngestMetadata::default(),
        )
        .expect("re-ingest asc");
    assert!(!inserted);
    assert_eq!(catalog.records.len(), 12);

    // Binary .gem and XML .gcs representations parse cleanly and produce distinct raw SHA-256s.
    let design = rb.to_design().expect("parse preset");
    let gem_bytes = serialize_gem_binary(&design);
    let (_, gem_inserted) = catalog
        .ingest_bytes(&gem_bytes, DesignFormat::Gem, IngestMetadata::default())
        .expect("ingest .gem");
    assert!(gem_inserted);

    let gcs_xml = serialize_gcs(&design);
    let (_, gcs_inserted) = catalog
        .ingest_bytes(
            gcs_xml.as_bytes(),
            DesignFormat::Gcs,
            IngestMetadata::default(),
        )
        .expect("ingest .gcs");
    assert!(gcs_inserted);
    assert_eq!(catalog.records.len(), 14);
}

#[test]
fn cli_roundtrip_list_inspect_analyze_export_obj_optimize() {
    let tmp = unique_temp_dir("ef_gemology_cli");
    let obj_path = tmp.join("round_brilliant.obj");
    let opt_asc_path = tmp.join("round_brilliant_opt.asc");

    // 1. list
    let list_out = Command::new(cli_bin())
        .args(["list", "--format", "json"])
        .output()
        .expect("run list");
    assert!(list_out.status.success(), "list failed: {list_out:?}");
    let list_text = String::from_utf8(list_out.stdout).expect("utf8");
    assert!(list_text.is_ascii());
    let list_json: Value = serde_json::from_str(&list_text).expect("parse list json");
    assert_eq!(list_json["count"], 12);

    // 2. inspect
    let insp_out = Command::new(cli_bin())
        .args(["inspect", "round_brilliant", "--format", "json"])
        .output()
        .expect("run inspect");
    assert!(insp_out.status.success(), "inspect failed: {insp_out:?}");
    let insp_json: Value = serde_json::from_slice(&insp_out.stdout).expect("parse inspect json");
    assert_eq!(insp_json["id"], "round_brilliant");
    assert_eq!(insp_json["is_watertight"], true);
    assert!(insp_json["facet_count"].as_u64().unwrap_or(0) >= 40);

    // 3. analyze
    let an_out = Command::new(cli_bin())
        .args([
            "analyze",
            "emerald",
            "--mineral",
            "emerald",
            "--grid-res",
            "8",
            "--spectral-samples",
            "3",
            "--format",
            "json",
        ])
        .output()
        .expect("run analyze");
    assert!(an_out.status.success(), "analyze failed: {an_out:?}");
    let an_json: Value = serde_json::from_slice(&an_out.stdout).expect("parse analyze json");
    assert_eq!(an_json["mineral"], "Emerald");
    assert!(an_json["optics"]["rays_traced"].as_u64().unwrap_or(0) > 0);

    // 4. export-obj
    let obj_out = Command::new(cli_bin())
        .args([
            "export-obj",
            "asscher",
            "--out",
            obj_path.to_str().expect("utf8 path"),
            "--format",
            "json",
        ])
        .output()
        .expect("run export-obj");
    assert!(obj_out.status.success(), "export-obj failed: {obj_out:?}");
    let obj_json: Value = serde_json::from_slice(&obj_out.stdout).expect("parse export-obj json");
    assert!(obj_json["triangle_count"].as_u64().unwrap_or(0) > 0);
    let written_obj = fs::read_to_string(&obj_path).expect("read exported obj");
    assert!(written_obj.contains("vn "));
    assert!(written_obj.contains("f "));

    // 5. optimize
    let opt_out = Command::new(cli_bin())
        .args([
            "optimize",
            "round_brilliant",
            "--mineral",
            "quartz",
            "--iterations",
            "2",
            "--step-deg",
            "1.5",
            "--out-asc",
            opt_asc_path.to_str().expect("utf8 path"),
            "--format",
            "json",
        ])
        .output()
        .expect("run optimize");
    assert!(opt_out.status.success(), "optimize failed: {opt_out:?}");
    let opt_json: Value = serde_json::from_slice(&opt_out.stdout).expect("parse optimize json");
    let init_score = opt_json["initial_score"].as_f64().expect("initial_score");
    let final_score = opt_json["final_score"].as_f64().expect("final_score");
    assert!(final_score >= init_score - 1.0e-9);
    assert!(opt_asc_path.is_file());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn synthetic_bust_orthographic_projection_produces_valid_intaglio_heightfield() {
    let (verts, indices) = build_synthetic_bust_geometry();
    let cfg = IntaglioProjectionConfig {
        width: 64,
        height: 64,
        axis: IntaglioProjectionAxis::FrontNegZ,
        background_margin_frac: 0.12,
        max_depth_mm: 2.6,
        bevel_radius_px: 2,
        bevel_strength: 0.5,
        depth_gamma: 1.0,
        bust_top_fraction: Some(0.50),
        invert_depth: false,
    };

    let rep1 = project_triangles_to_heightfield(&verts, &indices, &cfg).expect("project bust");
    let rep2 = project_triangles_to_heightfield(&verts, &indices, &cfg).expect("project bust 2");
    assert_eq!(rep1.heightfield_sha256, rep2.heightfield_sha256);
    assert_eq!(rep1.heightfield.width(), 64);
    assert_eq!(rep1.heightfield.height(), 64);
    assert!(rep1.covered_pixels > 100);
    assert!(rep1.min_depth >= 0.0);
    assert!(rep1.max_depth <= 1.0);
    assert!(rep1.max_depth > 0.85);

    // Outer border stays uncarved (0.0 background margin).
    assert!(rep1.heightfield.get_depth(0, 0) <= 1.0e-5);
    assert!(rep1.heightfield.get_depth(63, 63) <= 1.0e-5);

    // Center head/nose apex should be deeper than lower edge/background.
    let center_d = rep1.heightfield.sample_depth_bilinear(0.5, 0.35);
    let corner_d = rep1.heightfield.sample_depth_bilinear(0.05, 0.05);
    assert!(center_d > 0.5, "expected center peak > 0.5, got {center_d}");
    assert!(corner_d < 0.05, "expected corner margin ~0, got {corner_d}");

    // Verify compatibility with bevy_gemcut_core::intaglio raytracer.
    let preview = sample_intaglio_preview_metrics(
        &rep1,
        IntaglioMode::EssexDomeReverseIntaglio,
        CarvingFinish::FrostedMatte,
        1.544,
    );
    assert_eq!(preview.sampled_rays, 81);
    assert!(preview.relief_hits > 0);
    assert!(preview.tir_framed_rays > 0);
}

#[test]
fn mcp_stdio_roundtrip_handles_all_tools_including_intaglio_projection() {
    let tmp = unique_temp_dir("ef_gemology_mcp");
    let pmx_path = tmp.join("synthetic_bust.pmx");
    fs::write(&pmx_path, build_synthetic_bust_pmx_bytes()).expect("write synthetic pmx");

    let requests = vec![
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "gemology_list", "arguments": { "tag": "step" } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": { "name": "gemology_inspect", "arguments": { "target": "hexagon".replace("hexagon", "octagon") } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "gemology_analyze", "arguments": { "target": "round_brilliant", "mineral": "diamond", "grid_res": 6, "spectral_samples": 2 } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": { "name": "gemology_export_obj", "arguments": { "target": "trillion" } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 8, "method": "tools/call",
            "params": { "name": "gemology_optimize", "arguments": { "target": "asscher", "mineral": "corundum", "iterations": 1, "step_deg": 1.0 } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": {
                "name": "gemology_project_intaglio",
                "arguments": {
                    "pmx_path": pmx_path.to_str().expect("utf8 path"),
                    "width": 48,
                    "height": 48,
                    "bust_top_fraction": 0.55
                }
            }
        }),
    ];

    let mut child = Command::new(cli_bin())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn mcp server");

    {
        let mut stdin = child.stdin.take().expect("stdin");
        for req in &requests {
            writeln!(stdin, "{req}").expect("write mcp line");
        }
    }

    let stdout = child.stdout.take().expect("stdout");
    let lines: Vec<Value> = BufReader::new(stdout)
        .lines()
        .map(|l| serde_json::from_str(&l.expect("read line")).expect("parse jsonrpc"))
        .collect();
    let status = child.wait().expect("wait mcp");
    assert!(status.success());

    // Notification emits no reply -> 9 responses.
    assert_eq!(lines.len(), 9);
    assert_eq!(
        lines[0]["result"]["serverInfo"]["name"],
        "ef-gemology-catalog"
    );
    let tools = lines[2]["result"]["tools"].as_array().expect("tools list");
    assert_eq!(tools.len(), 6);
    assert_eq!(lines[3]["result"]["isError"], false);
    assert_eq!(lines[3]["result"]["structuredContent"]["count"], 3); // emerald, asscher, octagon
    assert_eq!(lines[4]["result"]["isError"], false);
    assert_eq!(lines[4]["result"]["structuredContent"]["id"], "octagon");
    assert_eq!(lines[5]["result"]["isError"], false);
    assert_eq!(lines[6]["result"]["isError"], false);
    assert!(
        lines[6]["result"]["structuredContent"]["triangle_count"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert_eq!(lines[7]["result"]["isError"], false);
    assert_eq!(lines[8]["result"]["isError"], false);
    assert!(
        lines[8]["result"]["structuredContent"]["covered_pixels"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn manifest_json_save_and_load_roundtrip() {
    let tmp = unique_temp_dir("ef_gemology_manifest");
    let path = tmp.join("catalog.json");
    let manifest = build_reference_catalog().expect("build catalog");
    manifest.save_json(&path).expect("save manifest");
    let loaded = CatalogManifest::load_json(&path).expect("load manifest");
    assert_eq!(manifest.records.len(), loaded.records.len());
    assert_eq!(manifest.records[0].sha256, loaded.records[0].sha256);
    let _ = fs::remove_dir_all(&tmp);
}

fn find_first_pmx(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("pmx"))
        {
            return Some(p);
        }
        if p.is_dir()
            && let Some(found) = find_first_pmx(&p, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

#[test]
fn optional_mirror_pmx_projection_smoke() {
    let Ok(mirror_dir) = env::var("HOYOVERSE_MODEL_MIRROR") else {
        return;
    };
    let root = Path::new(&mirror_dir);
    let Some(pmx_path) = find_first_pmx(root, 4) else {
        return;
    };
    let cfg = IntaglioProjectionConfig {
        width: 64,
        height: 64,
        bust_top_fraction: Some(0.35),
        ..IntaglioProjectionConfig::default()
    };
    let report = project_pmx_file_to_heightfield(&pmx_path, &cfg).expect("project mirrored pmx");
    assert!(report.covered_pixels > 0);
    assert!(report.min_depth >= 0.0 && report.max_depth <= 1.0);
}
