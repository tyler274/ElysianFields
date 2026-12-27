#![forbid(unsafe_code)]

use crate::WorktreeError;
use crate::git;
use crate::status::parse_worktree_porcelain;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Options controlling safe worktree and target-dir garbage collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcOptions {
    pub base_ref: String,
    #[serde(default)]
    pub target_dir_root: Option<PathBuf>,
    pub apply: bool,
    pub force: bool,
}

/// A merged or stale git worktree eligible for removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcCandidate {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub reason: String,
    pub reclaimable_bytes: u64,
    pub removed: bool,
}

/// An orphaned `target-*` directory eligible for removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrphanTargetCandidate {
    pub path: PathBuf,
    pub reclaimable_bytes: u64,
    pub removed: bool,
}

/// Report returned by [`run_gc`] in both `--dry-run` and `--apply` modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcReport {
    pub base_ref: String,
    pub base_commit: String,
    pub applied: bool,
    pub worktrees: Vec<GcCandidate>,
    pub orphan_targets: Vec<OrphanTargetCandidate>,
    pub total_reclaimable_bytes: u64,
    pub total_reclaimed_bytes: u64,
}

/// Identifies merged/prunable worktrees and orphaned `target-*` directories,
/// computing exact reclaimable bytes. Only deletes when `options.apply` is true.
pub fn run_gc(repo_path: &Path, options: &GcOptions) -> Result<GcReport, WorktreeError> {
    let primary = git::repo_toplevel(repo_path)?;
    let base_commit = git::rev_parse_commit(&primary, &options.base_ref)?;
    let porcelain_raw = git::git_ok(&primary, &["worktree", "list", "--porcelain"])?;
    let entries = parse_worktree_porcelain(&porcelain_raw);

    let mut retained_worktree_names: BTreeSet<String> = BTreeSet::new();
    let mut worktrees = Vec::new();

    for (idx, wt) in entries.iter().enumerate() {
        let wt_canon = std::fs::canonicalize(&wt.path).unwrap_or_else(|_| wt.path.clone());
        // Never remove the primary checkout (index 0 or matching repo toplevel).
        if idx == 0 || wt_canon == primary {
            continue;
        }

        let mut candidate_reason: Option<String> = None;

        if wt.prunable_reason.is_some() || !wt.path.exists() {
            candidate_reason = Some("prunable (directory missing)".to_string());
        } else if wt.locked_reason.is_none() || options.force {
            let merged = if !wt.head.is_empty() {
                git::is_ancestor(&primary, &wt.head, &base_commit).unwrap_or(false)
            } else {
                false
            };
            if merged {
                let (dirty, untracked) = git::status_paths(&wt.path).unwrap_or_default();
                if (dirty.is_empty() && untracked.is_empty()) || options.force {
                    candidate_reason = Some(format!("merged into {}", options.base_ref));
                }
            }
        }

        if let Some(reason) = candidate_reason {
            let reclaimable_bytes = if wt.path.exists() {
                dir_size_bytes(&wt.path)
            } else {
                0
            };
            let mut removed = false;
            if options.apply {
                let wt_str = wt.path.to_string_lossy();
                let remove_res = if wt.prunable_reason.is_some() || !wt.path.exists() {
                    git::git_raw(&primary, &["worktree", "prune"])
                } else if options.force {
                    git::git_raw(&primary, &["worktree", "remove", "--force", &wt_str])
                } else {
                    git::git_raw(&primary, &["worktree", "remove", &wt_str])
                };
                if remove_res.map(|o| o.status == 0).unwrap_or(false) {
                    removed = true;
                }
            }
            worktrees.push(GcCandidate {
                path: wt.path.clone(),
                branch: wt.branch.clone(),
                reason,
                reclaimable_bytes,
                removed,
            });
        } else if let Some(name) = wt.path.file_name().and_then(|n| n.to_str()) {
            retained_worktree_names.insert(name.to_string());
        }
    }

    if options.apply {
        let _prune = git::git_raw(&primary, &["worktree", "prune"]);
    }

    let mut orphan_targets = Vec::new();
    if let Some(ref target_root) = options.target_dir_root
        && target_root.is_dir()
    {
        let read_dir = std::fs::read_dir(target_root).map_err(|source| WorktreeError::Io {
            path: target_root.clone(),
            source,
        })?;
        for entry in read_dir {
            let entry = entry.map_err(|source| WorktreeError::Io {
                path: target_root.clone(),
                source,
            })?;
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(lane_name) = dir_name.strip_prefix("target-") else {
                continue;
            };
            if retained_worktree_names.contains(lane_name) {
                continue;
            }
            let reclaimable_bytes = dir_size_bytes(&path);
            let mut removed = false;
            if options.apply && std::fs::remove_dir_all(&path).is_ok() {
                removed = true;
            }
            orphan_targets.push(OrphanTargetCandidate {
                path,
                reclaimable_bytes,
                removed,
            });
        }
        orphan_targets.sort_by(|a, b| a.path.cmp(&b.path));
    }

    let total_reclaimable_bytes: u64 = worktrees
        .iter()
        .map(|w| w.reclaimable_bytes)
        .fold(0u64, u64::saturating_add)
        .saturating_add(
            orphan_targets
                .iter()
                .map(|t| t.reclaimable_bytes)
                .fold(0u64, u64::saturating_add),
        );

    let total_reclaimed_bytes: u64 = worktrees
        .iter()
        .filter(|w| w.removed)
        .map(|w| w.reclaimable_bytes)
        .fold(0u64, u64::saturating_add)
        .saturating_add(
            orphan_targets
                .iter()
                .filter(|t| t.removed)
                .map(|t| t.reclaimable_bytes)
                .fold(0u64, u64::saturating_add),
        );

    Ok(GcReport {
        base_ref: options.base_ref.clone(),
        base_commit,
        applied: options.apply,
        worktrees,
        orphan_targets,
        total_reclaimable_bytes,
        total_reclaimed_bytes,
    })
}

/// Computes recursive on-disk file bytes for a directory without following symlinks.
#[must_use]
pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        total = total.saturating_add(dir_size_bytes(&entry.path()));
    }
    total
}
