//! Regression tests from the ef-gemology-catalog deep audit.

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_gemology_catalog::{
    CatalogError, CatalogManifest, IntaglioProjError, IntaglioProjectionConfig, export_cut_obj,
    handle_request_line, inspect_cut, project_triangles_to_heightfield,
};
use serde_json::{Value, json};

#[test]
fn export_cut_obj_sanitizes_control_chars_and_newlines_in_object_name() {
    let report = export_cut_obj("asscher", Some("gem\nv 0 0 0\nf 1 2 3\r\t"), None)
        .expect("export should succeed");
    assert!(!report.object_name.contains('\n'));
    assert!(!report.object_name.contains('\r'));
    assert!(!report.object_name.contains('\t'));
    assert!(!report.object_name.contains(' '));
    assert!(!report.obj_text.contains("\nv 0 0 0\n"));
}

#[test]
fn inspect_cut_rejects_nul_byte_in_target() {
    let err = inspect_cut("round_brilliant\0bad", None).expect_err("must reject NUL byte");
    assert!(matches!(err, CatalogError::InvalidParam(_)));
}

#[test]
fn intaglio_projection_rejects_non_finite_depth_and_extreme_bounds() {
    let verts = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]];
    let indices = vec![0, 1, 2];

    for bad_depth in [0.0_f32, -1.0, f32::NAN, f32::INFINITY] {
        let cfg = IntaglioProjectionConfig {
            width: 8,
            height: 8,
            max_depth_mm: bad_depth,
            ..IntaglioProjectionConfig::default()
        };
        let err = project_triangles_to_heightfield(&verts, &indices, &cfg)
            .expect_err("bad max_depth_mm must fail");
        assert!(matches!(err, IntaglioProjError::InvalidParam(_)));
    }

    let huge_verts = vec![[-2.0e38, 0.0, 0.0], [2.0e38, 0.0, 0.0], [0.0, 1.0, 0.5]];
    let cfg = IntaglioProjectionConfig {
        width: 8,
        height: 8,
        ..IntaglioProjectionConfig::default()
    };
    let err = project_triangles_to_heightfield(&huge_verts, &indices, &cfg)
        .expect_err("overflowing bbox span must fail closed");
    assert!(matches!(err, IntaglioProjError::NoValidTriangles));
}

#[test]
fn mcp_rejects_f32_overflowing_max_depth_mm() {
    let req = json!({
        "jsonrpc": "2.0",
        "id": 42,
        "method": "tools/call",
        "params": {
            "name": "gemology_project_intaglio",
            "arguments": {
                "pmx_path": "nonexistent.pmx",
                "max_depth_mm": 1.0e40
            }
        }
    });
    let resp = handle_request_line(&req.to_string()).expect("response");
    let parsed: Value = serde_json::from_str(&resp).expect("valid json");
    assert_eq!(parsed["error"]["code"], -32602);
}

#[cfg(unix)]
#[test]
fn scan_directory_skips_symlink_loops() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = env::temp_dir().join(format!("ef_gem_symlink_{}_{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    std::os::unix::fs::symlink(&dir, dir.join("self_loop")).expect("create symlink loop");

    let mut manifest = CatalogManifest::new();
    let report = manifest
        .scan_directory(&dir, "MIT", "test", "test")
        .expect("scan must terminate cleanly");
    assert_eq!(report.scanned_files, 0);
    assert_eq!(report.failed_files, 0);

    let _ = fs::remove_dir_all(&dir);
}
