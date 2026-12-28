#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ef_lfs_publisher::{
    LfsDeltaPlan, LfsPublishError, PromoteConfig, build_lfs_upload_plan, promote_dist_to_lfs_stage,
};

static AUDIT_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    fn new(label: &str) -> Self {
        let seq = AUDIT_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ef-lfs-audit-{label}-{pid}-{seq}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn promoter_rejects_overlapping_dirs_control_chars_and_bad_virtual_prefix() {
    let tmp = ScopedTempDir::new("overlap");
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).expect("create src");

    let nested_stage = PromoteConfig {
        source_dir: src.clone(),
        stage_root: src.clone(),
        set_slug: "audit_set".to_owned(),
        virtual_prefix: "assets/generated_cards/audit_set".to_owned(),
        max_non_lfs_bytes: 1_024,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&nested_stage, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    let bad_ctrl = PromoteConfig {
        source_dir: PathBuf::from("src\x1b[31m"),
        stage_root: tmp.path().join("stage"),
        set_slug: "audit_set".to_owned(),
        virtual_prefix: "assets/generated_cards/audit_set".to_owned(),
        max_non_lfs_bytes: 1_024,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&bad_ctrl, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));

    for prefix in ["assets/has space", "C:/windows/path"] {
        let cfg = PromoteConfig {
            source_dir: src.clone(),
            stage_root: tmp.path().join("stage"),
            set_slug: "audit_set".to_owned(),
            virtual_prefix: prefix.to_owned(),
            max_non_lfs_bytes: 1_024,
        };
        assert!(matches!(
            promote_dist_to_lfs_stage(&cfg, ""),
            Err(LfsPublishError::InvalidPath { .. })
        ));
    }
}

#[cfg(unix)]
#[test]
fn promoter_rejects_symlink_inside_source_dir() {
    use std::os::unix::fs::symlink;

    let tmp = ScopedTempDir::new("symlink");
    let src = tmp.path().join("src");
    let stage = tmp.path().join("stage");
    let outside = tmp.path().join("outside.txt");
    fs::create_dir_all(&src).expect("create src");
    fs::write(&outside, b"secret").expect("write outside");
    symlink(&outside, src.join("link.txt")).expect("create symlink");

    let cfg = PromoteConfig {
        source_dir: src,
        stage_root: stage.clone(),
        set_slug: "audit_sym".to_owned(),
        virtual_prefix: "assets/generated_cards/audit_sym".to_owned(),
        max_non_lfs_bytes: 1024,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&cfg, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));
    assert!(!stage.exists());
}

#[test]
fn promoter_rejects_excessive_directory_depth() {
    let tmp = ScopedTempDir::new("depth");
    let src = tmp.path().join("src");
    let stage = tmp.path().join("stage");
    let mut cur = src.clone();
    for i in 0..=34 {
        cur = cur.join(format!("d{i}"));
    }
    fs::create_dir_all(&cur).expect("create deep dir");
    fs::write(cur.join("leaf.txt"), b"ok").expect("write leaf");

    let cfg = PromoteConfig {
        source_dir: src,
        stage_root: stage.clone(),
        set_slug: "audit_depth".to_owned(),
        virtual_prefix: "assets/generated_cards/audit_depth".to_owned(),
        max_non_lfs_bytes: 1024,
    };
    assert!(matches!(
        promote_dist_to_lfs_stage(&cfg, ""),
        Err(LfsPublishError::InvalidPath { .. })
    ));
    assert!(!stage.exists());
}

#[test]
fn upload_plan_rejects_dot_remotes_and_invalid_branch_segments() {
    let delta = LfsDeltaPlan {
        added_oids: Vec::new(),
        changed_oids: Vec::new(),
        unchanged_oids: Vec::new(),
        removed_paths: Vec::new(),
        bytes_to_upload: 0,
    };
    for bad_remote in [".", "origin."] {
        assert!(matches!(
            build_lfs_upload_plan(&delta, "audit_set", bad_remote, "main"),
            Err(LfsPublishError::InvalidGitRef {
                field: "remote",
                ..
            })
        ));
    }
    for bad_branch in ["foo.lock/bar", "foo./bar", "foo/.bar", "foo/./bar"] {
        assert!(matches!(
            build_lfs_upload_plan(&delta, "audit_set", "origin", bad_branch),
            Err(LfsPublishError::InvalidGitRef {
                field: "branch",
                ..
            })
        ));
    }
}
