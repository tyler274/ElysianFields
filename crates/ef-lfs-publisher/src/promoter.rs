//! Fail-closed Git-LFS staging promoter (`dist/card_assets/<set>/` -> `assets/generated_cards/<set>/`).

use std::fs;
use std::path::{Component, Path, PathBuf};

use ef_mtg_importer::{LfsAuditReport, audit_lfs_directory_with_prefix};
use serde::{Deserialize, Serialize};

use crate::LfsPublishError;

/// Maximum recursive directory depth scanned when promoting staged assets.
const MAX_PROMOTE_DIR_DEPTH: usize = 32;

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
    if cfg.source_dir == staged_dir
        || staged_dir.starts_with(&cfg.source_dir)
        || cfg.source_dir.starts_with(&staged_dir)
    {
        return Err(LfsPublishError::InvalidPath {
            path: staged_dir.display().to_string(),
            reason: "source_dir and destination staged_dir must be disjoint".to_owned(),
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
        files_copied = files_copied.saturating_add(1);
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

fn is_invisible_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn has_forbidden_percent_encoding(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    ["%2e", "%2f", "%5c", "%00", "%25", "%3a", "%40"]
        .iter()
        .any(|pat| lower.contains(pat))
}

fn validate_fs_path(path: &Path, label: &str) -> Result<(), LfsPublishError> {
    if path.as_os_str().is_empty() {
        return Err(LfsPublishError::InvalidPath {
            path: String::new(),
            reason: format!("{label} must not be empty"),
        });
    }
    let display = path.to_string_lossy();
    if display
        .chars()
        .any(|ch| ch.is_control() || is_invisible_format_char(ch))
    {
        return Err(LfsPublishError::InvalidPath {
            path: path.display().to_string(),
            reason: format!("{label} must not contain control or invisible format characters"),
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
    if prefix.chars().any(|ch| {
        char::is_control(ch) || ch.is_whitespace() || is_invisible_format_char(ch) || ch == ':'
    }) {
        return Err(LfsPublishError::InvalidPath {
            path: prefix.to_owned(),
            reason: "virtual_prefix must not contain control, invisible format, whitespace, or `:`"
                .to_owned(),
        });
    }
    if has_forbidden_percent_encoding(prefix) {
        return Err(LfsPublishError::InvalidPath {
            path: prefix.to_owned(),
            reason: "virtual_prefix must not contain percent-encoded traversal or separators"
                .to_owned(),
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

pub(crate) fn validate_relative_path_str(path: &str) -> Result<(), LfsPublishError> {
    if path.is_empty() {
        return Err(LfsPublishError::InvalidPath {
            path: String::new(),
            reason: "relative asset path must not be empty".to_owned(),
        });
    }
    if path
        .chars()
        .any(|ch| ch.is_control() || is_invisible_format_char(ch) || ch == ':' || ch == '\\')
    {
        return Err(LfsPublishError::InvalidPath {
            path: path.to_owned(),
            reason: "relative asset path contains control, invisible format, `:`, or `\\`"
                .to_owned(),
        });
    }
    if has_forbidden_percent_encoding(path) {
        return Err(LfsPublishError::InvalidPath {
            path: path.to_owned(),
            reason: "relative asset path must not contain percent-encoded traversal or separators"
                .to_owned(),
        });
    }
    if path.starts_with('/') {
        return Err(LfsPublishError::InvalidPath {
            path: path.to_owned(),
            reason: "relative asset path must not be absolute".to_owned(),
        });
    }
    if path
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(LfsPublishError::InvalidPath {
            path: path.to_owned(),
            reason: "relative asset path must contain only normal segments".to_owned(),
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
    let raw = rel.to_string_lossy();
    if raw
        .chars()
        .any(|ch| ch.is_control() || is_invisible_format_char(ch))
        || has_forbidden_percent_encoding(&raw)
    {
        return Err(LfsPublishError::InvalidPath {
            path: rel.display().to_string(),
            reason:
                "relative asset path must not contain control, invisible format, or encoded traversal chars"
                    .to_owned(),
        });
    }
    Ok(())
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), LfsPublishError> {
    collect_files_recursive_inner(dir, 0, out)
}

fn collect_files_recursive_inner(
    dir: &Path,
    depth: usize,
    out: &mut Vec<PathBuf>,
) -> Result<(), LfsPublishError> {
    if depth > MAX_PROMOTE_DIR_DEPTH {
        return Err(LfsPublishError::InvalidPath {
            path: dir.display().to_string(),
            reason: format!("directory depth exceeds maximum {MAX_PROMOTE_DIR_DEPTH}"),
        });
    }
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
        if file_type.is_symlink() {
            return Err(LfsPublishError::InvalidPath {
                path: path.display().to_string(),
                reason: "symlinks are not allowed inside source_dir during promotion".to_owned(),
            });
        }
        if file_type.is_dir() {
            collect_files_recursive_inner(&path, depth.saturating_add(1), out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}
