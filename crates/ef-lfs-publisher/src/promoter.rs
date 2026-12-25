//! Fail-closed Git-LFS staging promoter (`dist/card_assets/<set>/` -> `assets/generated_cards/<set>/`).

use std::fs;
use std::path::{Component, Path, PathBuf};

use ef_mtg_importer::{LfsAuditReport, audit_lfs_directory_with_prefix};
use serde::{Deserialize, Serialize};

use crate::LfsPublishError;

/// Configuration for auditing and promoting generated card assets into the Git-LFS stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromoteConfig {
    /// Directory containing generated distribution artifacts (for example `dist/card_assets/<set>`).
    pub source_dir: PathBuf,
    /// Root directory where staged sets are placed (for example `assets/generated_cards`).
    pub stage_root: PathBuf,
    /// Strictly validated lowercase set slug (`[a-z0-9_-]`, non-empty, no leading `-`).
    pub set_slug: String,
    /// Repository-relative prefix prepended before matching `.gitattributes` rules.
    pub virtual_prefix: String,
    /// Maximum byte size permitted for non-LFS binary files during the pre-copy audit.
    pub max_non_lfs_bytes: u64,
}

/// Summary returned after an audited asset promotion finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotionReport {
    /// Validated set slug that was promoted.
    pub set_slug: String,
    /// Destination directory (`<stage_root>/<set_slug>`).
    pub staged_dir: PathBuf,
    /// Number of files copied into `staged_dir`.
    pub files_copied: usize,
    /// Number of files routed through Git-LFS according to `.gitattributes`.
    pub lfs_tracked_files: usize,
    /// Number of plain-text or non-LFS files promoted alongside LFS pointers.
    pub plain_text_files: usize,
    /// Total bytes across all LFS-tracked files.
    pub total_lfs_bytes: u64,
    /// Full audit report produced before any files were copied.
    pub audit_report: LfsAuditReport,
    /// `true` when the promotion passed all checks and completed cleanly.
    pub passed: bool,
}

/// Validates that `slug` is non-empty, starts with `[a-z0-9_]`, and contains only `[a-z0-9_-]`.
pub fn validate_set_slug(slug: &str) -> Result<(), LfsPublishError> {
    if slug.is_empty() {
        return Err(LfsPublishError::InvalidSetSlug {
            value: slug.to_owned(),
            reason: "set slug must not be empty".to_owned(),
        });
    }
    if slug.starts_with('-') {
        return Err(LfsPublishError::InvalidSetSlug {
            value: slug.to_owned(),
            reason: "set slug must not start with `-`".to_owned(),
        });
    }
    if !slug
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
    {
        return Err(LfsPublishError::InvalidSetSlug {
            value: slug.to_owned(),
            reason: "set slug may only contain ASCII lowercase letters, digits, `_`, and `-`"
                .to_owned(),
        });
    }
    Ok(())
}

/// Audits `cfg.source_dir` against `gitattributes` and copies verified files into `<stage_root>/<set_slug>/`.
///
/// Fails closed before creating destination directories or copying any bytes if validation fails
/// or if the pre-copy audit detects untracked large binaries.
pub fn promote_dist_to_lfs_stage(
    cfg: &PromoteConfig,
    gitattributes: &str,
) -> Result<PromotionReport, LfsPublishError> {
    validate_set_slug(&cfg.set_slug)?;
    validate_fs_path(&cfg.source_dir, "source_dir")?;
    validate_fs_path(&cfg.stage_root, "stage_root")?;
    validate_virtual_prefix(&cfg.virtual_prefix)?;

    let staged_dir = cfg.stage_root.join(&cfg.set_slug);
    if cfg.source_dir == staged_dir {
        return Err(LfsPublishError::InvalidPath {
            path: staged_dir.display().to_string(),
            reason: "source_dir and destination staged_dir must be distinct".to_owned(),
        });
    }

    let audit_report = audit_lfs_directory_with_prefix(
        &cfg.source_dir,
        &cfg.virtual_prefix,
        gitattributes,
        cfg.max_non_lfs_bytes,
    )?;

    if !audit_report.passed {
        return Err(LfsPublishError::AuditFailed {
            set_slug: cfg.set_slug.clone(),
            untracked_files: audit_report.untracked_large_binaries,
        });
    }

    let mut source_files = Vec::new();
    collect_files_recursive(&cfg.source_dir, &mut source_files)?;
    source_files.sort();

    let mut copy_plan = Vec::with_capacity(source_files.len());
    for src_path in source_files {
        let rel =
            src_path
                .strip_prefix(&cfg.source_dir)
                .map_err(|err| LfsPublishError::InvalidPath {
                    path: src_path.display().to_string(),
                    reason: format!("file escaped source_dir during promotion: {err}"),
                })?;
        validate_relative_file_path(rel)?;
        let dst_path = staged_dir.join(rel);
        copy_plan.push((src_path, dst_path));
    }

    fs::create_dir_all(&staged_dir).map_err(|source| LfsPublishError::Io {
        path: staged_dir.display().to_string(),
        source,
    })?;

    let mut files_copied = 0usize;
    for (src_path, dst_path) in copy_plan {
        if let Some(parent) = dst_path.parent() {
            fs::create_dir_all(parent).map_err(|source| LfsPublishError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        fs::copy(&src_path, &dst_path).map_err(|source| LfsPublishError::Io {
            path: dst_path.display().to_string(),
            source,
        })?;
        files_copied += 1;
    }

    Ok(PromotionReport {
        set_slug: cfg.set_slug.clone(),
        staged_dir,
        files_copied,
        lfs_tracked_files: audit_report.lfs_tracked_files,
        plain_text_files: audit_report.plain_text_files,
        total_lfs_bytes: audit_report.total_lfs_bytes,
        audit_report,
        passed: true,
    })
}

fn validate_fs_path(path: &Path, label: &str) -> Result<(), LfsPublishError> {
    if path.as_os_str().is_empty() {
        return Err(LfsPublishError::InvalidPath {
            path: String::new(),
            reason: format!("{label} must not be empty"),
        });
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(LfsPublishError::InvalidPath {
            path: path.display().to_string(),
            reason: format!("{label} must not contain `..` path traversal"),
        });
    }
    Ok(())
}

fn validate_virtual_prefix(prefix: &str) -> Result<(), LfsPublishError> {
    if prefix.chars().any(char::is_control) {
        return Err(LfsPublishError::InvalidPath {
            path: prefix.to_owned(),
            reason: "virtual_prefix must not contain control characters".to_owned(),
        });
    }
    if prefix.starts_with('/') || prefix.starts_with('\\') {
        return Err(LfsPublishError::InvalidPath {
            path: prefix.to_owned(),
            reason: "virtual_prefix must be relative".to_owned(),
        });
    }
    if prefix.split(['/', '\\']).any(|segment| segment == "..") {
        return Err(LfsPublishError::InvalidPath {
            path: prefix.to_owned(),
            reason: "virtual_prefix must not contain `..` path traversal".to_owned(),
        });
    }
    Ok(())
}

fn validate_relative_file_path(rel: &Path) -> Result<(), LfsPublishError> {
    if rel.as_os_str().is_empty() {
        return Err(LfsPublishError::InvalidPath {
            path: String::new(),
            reason: "relative asset path must not be empty".to_owned(),
        });
    }
    if !rel
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(LfsPublishError::InvalidPath {
            path: rel.display().to_string(),
            reason: "relative asset path must contain only normal segments".to_owned(),
        });
    }
    Ok(())
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), LfsPublishError> {
    let entries = fs::read_dir(dir).map_err(|source| LfsPublishError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    for item in entries {
        let entry = item.map_err(|source| LfsPublishError::Io {
            path: dir.display().to_string(),
            source,
        })?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|source| LfsPublishError::Io {
            path: path.display().to_string(),
            source,
        })?;
        if file_type.is_dir() {
            collect_files_recursive(&path, out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}
