#![forbid(unsafe_code)]
//! G144.80 QA suite for `ef-lfs-publisher`.
//!
//! Covers invisible/bidi format-character and percent-encoded traversal rejection
//! across `promote_dist_to_lfs_stage` and `try_build_cdn_pack_index`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ef_lfs_publisher::{
    LfsPublishError, PromoteConfig, promote_dist_to_lfs_stage, try_build_cdn_pack_index,
};
use ef_mtg_importer::{LfsAssetEntry, LfsAuditReport, sha256_hex};

static G144_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct ScopedTempDir(PathBuf);

impl ScopedTempDir {
    fn new(label: &str) -> Self {
        let seq = G144_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ef-lfs-g144-{label}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn single_entry_audit(relative_path: &str, oid: String) -> LfsAuditReport {
    LfsAuditReport {
        root_dir: "dist".to_owned(),
        total_files: 1,
        lfs_tracked_files: 1,
        plain_text_files: 0,
        total_lfs_bytes: 32,
        untracked_large_binaries: Vec::new(),
        entries: vec![LfsAssetEntry {
            relative_path: relative_path.to_owned(),
            size_bytes: 32,
            sha256_hex: oid,
            lfs_pointer_text: None,
            tracked_by_lfs: true,
            requires_lfs: true,
        }],
        passed: true,
        manifest_hash: 0,
    }
}

#[test]
fn promoter_rejects_bidi_invisible_and_percent_encoded_prefixes_and_paths() {
    let tmp = ScopedTempDir::new("prefix");
    let src = tmp.0.join("src");
    fs::create_dir_all(&src).expect("create src");

    for bad_prefix in [
        "assets/\u{202E}cards",
        "assets/\u{200B}cards",
        "assets/\u{180E}cards",
        "assets/\u{FEFF}cards",
        "assets/%2e%2e/escape",
        "assets/foo%2fbar",
        "assets/foo%5cbar",
        "assets/foo%00bar",
        "assets/foo%252e",
    ] {
        let cfg = PromoteConfig {
            source_dir: src.clone(),
            stage_root: tmp.0.join("stage"),
            set_slug: "g144_set".to_owned(),
            virtual_prefix: bad_prefix.to_owned(),
            max_non_lfs_bytes: 512,
        };
        assert!(
            matches!(
                promote_dist_to_lfs_stage(&cfg, ""),
                Err(LfsPublishError::InvalidPath { .. })
            ),
            "expected reject for virtual_prefix {bad_prefix:?}"
        );
    }

    for bad_fs in ["dist\u{200B}/set", "dist\u{202E}/set", "dist\u{2066}/set"] {
        let cfg = PromoteConfig {
            source_dir: PathBuf::from(bad_fs),
            stage_root: tmp.0.join("stage"),
            set_slug: "g144_set".to_owned(),
            virtual_prefix: "assets/generated_cards/g144_set".to_owned(),
            max_non_lfs_bytes: 512,
        };
        assert!(
            matches!(
                promote_dist_to_lfs_stage(&cfg, ""),
                Err(LfsPublishError::InvalidPath { .. })
            ),
            "expected reject for source_dir {bad_fs:?}"
        );
    }
}

#[test]
fn pack_index_rejects_traversal_encoded_and_bidi_relative_paths() {
    let valid_oid = sha256_hex(b"g144-valid-pack-object");
    let ok = try_build_cdn_pack_index(&single_entry_audit("cards/001.png", valid_oid.clone()), "s")
        .expect("clean relative path accepted");
    assert_eq!(ok.entries.len(), 1);
    assert_eq!(ok.total_lfs_bytes, 32);

    for bad_path in [
        "",
        "/abs/card.png",
        "../escape.png",
        "cards/../escape.png",
        "cards/./001.png",
        r"cards\001.png",
        "C:/win/001.png",
        "cards/001\n.png",
        "cards/\u{200B}001.png",
        "cards/\u{202E}001.png",
        "cards/%2e%2e/001.png",
        "cards/001%2f.png",
        "cards/001%5c.png",
        "cards/001%00.png",
        "cards/001%252e.png",
    ] {
        let audit = single_entry_audit(bad_path, valid_oid.clone());
        assert!(
            matches!(
                try_build_cdn_pack_index(&audit, "g144_set"),
                Err(LfsPublishError::InvalidPath { .. })
            ),
            "expected reject for relative_path {bad_path:?}"
        );
    }
}
