#![forbid(unsafe_code)]

use crate::WorktreeError;
use crate::git;
use crate::manifest::{
    MANIFEST_FILENAME, WaveManifest, is_forbidden_path, normalize_repo_path, path_matches_pattern,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Parsed entry from `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PorcelainWorktree {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    #[serde(default)]
    pub locked_reason: Option<String>,
    #[serde(default)]
    pub prunable_reason: Option<String>,
}

/// Classification of live ownership audit findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnershipFindingKind {
    OutOfBoundsEdit,
    CrossLaneCollision,
    ForbiddenPathTouched,
    MissingWorktree,
}

/// Actionable ownership or isolation violation detected by [`audit_wave_status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipFinding {
    pub kind: OwnershipFindingKind,
    pub path: String,
    pub lanes: Vec<String>,
    pub detail: String,
}

/// Live status snapshot for a single wave lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneStatus {
    pub name: String,
    pub branch: String,
    pub actual_branch: Option<String>,
    pub worktree_path: PathBuf,
    pub exists: bool,
    pub head_commit: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub dirty_files: Vec<String>,
    pub untracked_files: Vec<String>,
    pub committed_files: Vec<String>,
    pub shared_edits: Vec<String>,
    pub out_of_bounds_files: Vec<String>,
}

/// Aggregated status and ownership collision audit for a wave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveStatusReport {
    pub wave_id: String,
    pub base_ref: String,
    pub base_commit: String,
    pub lanes: Vec<LaneStatus>,
    pub findings: Vec<OwnershipFinding>,
    pub clean: bool,
}

/// Parses `git worktree list --porcelain` output into structured entries.
#[must_use]
pub fn parse_worktree_porcelain(output: &str) -> Vec<PorcelainWorktree> {
    let mut entries = Vec::new();
    let mut current: Option<PorcelainWorktree> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(PorcelainWorktree {
                path: PathBuf::from(path),
                head: String::new(),
                branch: None,
                detached: false,
                bare: false,
                locked_reason: None,
                prunable_reason: None,
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(head) = line.strip_prefix("HEAD ") {
                entry.head = head.to_string();
            } else if let Some(branch) = line.strip_prefix("branch ") {
                let short = branch.strip_prefix("refs/heads/").unwrap_or(branch);
                entry.branch = Some(short.to_string());
            } else if line == "detached" {
                entry.detached = true;
            } else if line == "bare" {
                entry.bare = true;
            } else if line == "locked" {
                entry.locked_reason = Some(String::new());
            } else if let Some(reason) = line.strip_prefix("locked ") {
                entry.locked_reason = Some(reason.to_string());
            } else if line == "prunable" {
                entry.prunable_reason = Some(String::new());
            } else if let Some(reason) = line.strip_prefix("prunable ") {
                entry.prunable_reason = Some(reason.to_string());
            }
        }
    }
    if let Some(entry) = current.take() {
        entries.push(entry);
    }
    entries
}

/// Audits all lanes in `manifest` against live `git worktree` state and ownership boundaries.
pub fn audit_wave_status(
    repo_path: &Path,
    manifest: &WaveManifest,
) -> Result<WaveStatusReport, WorktreeError> {
    let primary = git::repo_toplevel(repo_path)?;
    let porcelain_raw = git::git_ok(&primary, &["worktree", "list", "--porcelain"])?;
    let registered = parse_worktree_porcelain(&porcelain_raw);

    let shared_patterns: Vec<String> = manifest
        .shared_additive_paths
        .iter()
        .map(|s| normalize_repo_path(s))
        .collect();

    let mut lane_statuses = Vec::with_capacity(manifest.lanes.len());
    let mut findings = Vec::new();
    let mut path_to_lanes: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for lane in &manifest.lanes {
        let lane_canon = std::fs::canonicalize(&lane.worktree_path)
            .unwrap_or_else(|_| lane.worktree_path.clone());
        let reg_entry = registered.iter().find(|wt| {
            let reg_canon = std::fs::canonicalize(&wt.path).unwrap_or_else(|_| wt.path.clone());
            reg_canon == lane_canon
        });

        let exists = lane.worktree_path.exists() && reg_entry.is_some();
        if !exists {
            findings.push(OwnershipFinding {
                kind: OwnershipFindingKind::MissingWorktree,
                path: lane.worktree_path.to_string_lossy().into_owned(),
                lanes: vec![lane.name.clone()],
                detail: format!(
                    "worktree for lane '{}' is missing or unregistered",
                    lane.name
                ),
            });
            lane_statuses.push(LaneStatus {
                name: lane.name.clone(),
                branch: lane.branch.clone(),
                actual_branch: reg_entry.and_then(|e| e.branch.clone()),
                worktree_path: lane.worktree_path.clone(),
                exists: false,
                head_commit: reg_entry.map(|e| e.head.clone()).filter(|s| !s.is_empty()),
                ahead: 0,
                behind: 0,
                dirty_files: Vec::new(),
                untracked_files: Vec::new(),
                committed_files: Vec::new(),
                shared_edits: Vec::new(),
                out_of_bounds_files: Vec::new(),
            });
            continue;
        }

        let head_commit = git::git_ok(&lane.worktree_path, &["rev-parse", "HEAD"]).ok();
        let actual_branch = git::current_branch(&lane.worktree_path)?;
        let (ahead, behind) =
            git::ahead_behind(&lane.worktree_path, &manifest.base_commit, "HEAD")?;
        let (dirty_files, untracked_files) = git::status_paths(&lane.worktree_path)?;
        let committed_files =
            git::diff_name_only(&lane.worktree_path, &manifest.base_commit, "HEAD")?;

        let mut touched = BTreeSet::new();
        for p in committed_files
            .iter()
            .chain(dirty_files.iter())
            .chain(untracked_files.iter())
        {
            let norm = normalize_repo_path(p);
            if !norm.is_empty() && norm != MANIFEST_FILENAME {
                touched.insert(norm);
            }
        }

        let mut shared_edits = Vec::new();
        let mut out_of_bounds_files = Vec::new();

        for path in &touched {
            if is_forbidden_path(path, &manifest.forbidden_paths) {
                findings.push(OwnershipFinding {
                    kind: OwnershipFindingKind::ForbiddenPathTouched,
                    path: path.clone(),
                    lanes: vec![lane.name.clone()],
                    detail: format!("lane '{}' modified forbidden path '{}'", lane.name, path),
                });
            }

            let is_shared = shared_patterns
                .iter()
                .any(|pat| path_matches_pattern(path, pat));
            let is_owned = lane
                .owned_paths
                .iter()
                .any(|pat| path_matches_pattern(path, pat));

            if is_shared {
                shared_edits.push(path.clone());
                continue;
            }
            path_to_lanes
                .entry(path.clone())
                .or_default()
                .push(lane.name.clone());

            if !is_owned {
                out_of_bounds_files.push(path.clone());
                findings.push(OwnershipFinding {
                    kind: OwnershipFindingKind::OutOfBoundsEdit,
                    path: path.clone(),
                    lanes: vec![lane.name.clone()],
                    detail: format!(
                        "lane '{}' touched '{}' outside owned_paths {:?}",
                        lane.name, path, lane.owned_paths
                    ),
                });
            }
        }

        lane_statuses.push(LaneStatus {
            name: lane.name.clone(),
            branch: lane.branch.clone(),
            actual_branch,
            worktree_path: lane.worktree_path.clone(),
            exists: true,
            head_commit,
            ahead,
            behind,
            dirty_files,
            untracked_files,
            committed_files,
            shared_edits,
            out_of_bounds_files,
        });
    }

    for (path, lanes) in path_to_lanes {
        if lanes.len() > 1 {
            findings.push(OwnershipFinding {
                kind: OwnershipFindingKind::CrossLaneCollision,
                path: path.clone(),
                lanes: lanes.clone(),
                detail: format!(
                    "path '{}' was modified by multiple lanes: {}",
                    path,
                    lanes.join(", ")
                ),
            });
        }
    }

    let clean = findings.is_empty();
    Ok(WaveStatusReport {
        wave_id: manifest.wave_id.clone(),
        base_ref: manifest.base_ref.clone(),
        base_commit: manifest.base_commit.clone(),
        lanes: lane_statuses,
        findings,
        clean,
    })
}

/// Formats a [`WaveStatusReport`] as a concise ASCII table for CLI output.
#[must_use]
pub fn format_status_table(report: &WaveStatusReport) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Wave: {}  Base: {} ({})",
        report.wave_id,
        report.base_ref,
        short_sha(&report.base_commit)
    ));
    lines.push(format!(
        "{:<18} {:<24} {:<10} {:>6} {:>6} {:>6} {:>6} {:>6}",
        "LANE", "BRANCH", "HEAD", "AHEAD", "BEHIND", "DIRTY", "UNTRK", "OOB"
    ));
    lines.push("-".repeat(92));
    for lane in &report.lanes {
        let head = lane
            .head_commit
            .as_deref()
            .map(short_sha)
            .unwrap_or("MISSING");
        let branch = lane.actual_branch.as_deref().unwrap_or(&lane.branch);
        lines.push(format!(
            "{:<18} {:<24} {:<10} {:>6} {:>6} {:>6} {:>6} {:>6}",
            truncate(&lane.name, 18),
            truncate(branch, 24),
            head,
            lane.ahead,
            lane.behind,
            lane.dirty_files.len(),
            lane.untracked_files.len(),
            lane.out_of_bounds_files.len()
        ));
    }
    if report.findings.is_empty() {
        lines.push("Audit: CLEAN (zero ownership collisions or out-of-bounds edits)".to_string());
    } else {
        lines.push(format!("Audit: {} FINDING(S)", report.findings.len()));
        for finding in &report.findings {
            lines.push(format!(
                "  - [{:?}] {}: {}",
                finding.kind, finding.path, finding.detail
            ));
        }
    }
    lines.join("\n")
}

fn short_sha(sha: &str) -> &str {
    match sha.char_indices().nth(8) {
        Some((idx, _)) => &sha[..idx],
        None => sha,
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('~');
        out
    }
}
