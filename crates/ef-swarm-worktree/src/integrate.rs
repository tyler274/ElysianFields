#![forbid(unsafe_code)]

use crate::WorktreeError;
use crate::cargo_union::resolve_cargo_toml_conflicts;
use crate::git;
use crate::hygiene::{CleanRoomPolicy, HygieneReport, scan_diff_added_lines};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Input configuration for sequential wave integration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrateRequest {
    pub target_branch: String,
    pub lane_branches: Vec<String>,
    pub hygiene_policy: CleanRoomPolicy,
    pub fail_fast: bool,
    pub rollback_on_hygiene_failure: bool,
}

/// Outcome category for merging a single lane branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneMergeStatus {
    MergedCleanly,
    MergedWithCargoUnion,
    ConflictAborted,
    HygieneRolledBack,
}

/// Structured merge result for a single lane branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneMergeOutcome {
    pub branch: String,
    pub status: LaneMergeStatus,
    pub merge_commit: Option<String>,
    pub cargo_conflicts_resolved: usize,
    pub cargo_added_members: Vec<String>,
    pub unresolved_files: Vec<String>,
    pub hygiene: Option<HygieneReport>,
}

/// Aggregate result of running [`integrate_wave`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationReport {
    pub target_branch: String,
    pub start_commit: String,
    pub final_commit: String,
    pub outcomes: Vec<LaneMergeOutcome>,
    pub total_cargo_conflicts_resolved: usize,
    pub hygiene_violations: usize,
    pub passed: bool,
}

/// Sequentially merges `request.lane_branches` into `request.target_branch`,
/// automatically resolving additive diff3 `Cargo.toml` `[workspace] members`
/// conflicts and enforcing the clean-room hygiene scanner on added lines.
pub fn integrate_wave(
    repo_path: &Path,
    request: &IntegrateRequest,
) -> Result<IntegrationReport, WorktreeError> {
    if request.lane_branches.is_empty() {
        return Err(WorktreeError::Validation(
            "integrate requires at least one lane branch".to_string(),
        ));
    }
    git::validate_git_ref(&request.target_branch)?;
    for branch in &request.lane_branches {
        git::validate_git_ref(branch)?;
    }
    let root = git::repo_toplevel(repo_path)?;
    if !git::branch_exists(&root, &request.target_branch)? {
        return Err(WorktreeError::Validation(format!(
            "target integration branch '{}' does not exist",
            request.target_branch
        )));
    }

    git::git_ok(&root, &["checkout", &request.target_branch])?;
    let start_commit = git::rev_parse_commit(&root, "HEAD")?;

    let mut outcomes = Vec::with_capacity(request.lane_branches.len());
    let mut total_cargo_conflicts_resolved = 0usize;
    let mut total_hygiene_violations = 0usize;
    let mut all_passed = true;

    for branch in &request.lane_branches {
        let pre_merge = git::rev_parse_commit(&root, "HEAD")?;
        let msg = format!("merge(wave): integrate lane branch {branch}");
        let merge_out = git::git_raw(
            &root,
            &[
                "-c",
                "merge.conflictStyle=diff3",
                "-c",
                "rerere.enabled=false",
                "-c",
                "rerere.autoUpdate=false",
                "merge",
                "--no-ff",
                "--no-edit",
                "-m",
                &msg,
                branch,
            ],
        )?;

        let mut cargo_conflicts_resolved = 0usize;
        let mut cargo_added_members = Vec::new();
        let mut status = LaneMergeStatus::MergedCleanly;

        if merge_out.status != 0 {
            let unmerged = git::unmerged_files(&root)?;
            let mut remaining = Vec::new();

            for file in &unmerged {
                if file == "Cargo.toml" {
                    let cargo_path = root.join("Cargo.toml");
                    let is_regular_file =
                        std::fs::symlink_metadata(&cargo_path).is_ok_and(|m| m.is_file());
                    if !is_regular_file {
                        remaining.push(file.clone());
                        continue;
                    }
                    let raw = std::fs::read_to_string(&cargo_path).map_err(|source| {
                        WorktreeError::Io {
                            path: cargo_path.clone(),
                            source,
                        }
                    })?;
                    match resolve_cargo_toml_conflicts(&raw) {
                        Ok(res) if res.conflicts_resolved > 0 && res.unresolved_conflicts == 0 => {
                            std::fs::write(&cargo_path, &res.content).map_err(|source| {
                                WorktreeError::Io {
                                    path: cargo_path.clone(),
                                    source,
                                }
                            })?;
                            git::git_ok(&root, &["add", "Cargo.toml"])?;
                            cargo_conflicts_resolved += res.conflicts_resolved;
                            cargo_added_members.extend(res.added_members);
                        }
                        _ => remaining.push(file.clone()),
                    }
                } else {
                    remaining.push(file.clone());
                }
            }

            if !remaining.is_empty() || unmerged.is_empty() {
                let _abort = git::git_raw(&root, &["merge", "--abort"]);
                all_passed = false;
                outcomes.push(LaneMergeOutcome {
                    branch: branch.clone(),
                    status: LaneMergeStatus::ConflictAborted,
                    merge_commit: None,
                    cargo_conflicts_resolved: 0,
                    cargo_added_members: Vec::new(),
                    unresolved_files: if remaining.is_empty() {
                        vec![merge_out.stderr.trim().to_string()]
                    } else {
                        remaining
                    },
                    hygiene: None,
                });
                if request.fail_fast {
                    break;
                }
                continue;
            }

            git::git_ok(
                &root,
                &[
                    "-c",
                    "rerere.enabled=false",
                    "commit",
                    "--no-edit",
                    "-m",
                    &msg,
                ],
            )?;
            status = LaneMergeStatus::MergedWithCargoUnion;
            total_cargo_conflicts_resolved += cargo_conflicts_resolved;
        }

        let merge_commit = git::rev_parse_commit(&root, "HEAD")?;
        let hygiene = if request.hygiene_policy.rules.is_empty() {
            None
        } else {
            Some(scan_diff_added_lines(
                &root,
                &pre_merge,
                Some(&merge_commit),
                &request.hygiene_policy,
            )?)
        };

        let mut recorded_commit = Some(merge_commit);
        if let Some(ref report) = hygiene
            && !report.passed
        {
            total_hygiene_violations += report.violations.len();
            all_passed = false;
            if request.rollback_on_hygiene_failure {
                git::git_ok(&root, &["reset", "--hard", &pre_merge])?;
                status = LaneMergeStatus::HygieneRolledBack;
                recorded_commit = None;
            }
            outcomes.push(LaneMergeOutcome {
                branch: branch.clone(),
                status,
                merge_commit: recorded_commit,
                cargo_conflicts_resolved,
                cargo_added_members,
                unresolved_files: Vec::new(),
                hygiene,
            });
            if request.fail_fast {
                break;
            }
            continue;
        }

        outcomes.push(LaneMergeOutcome {
            branch: branch.clone(),
            status,
            merge_commit: recorded_commit,
            cargo_conflicts_resolved,
            cargo_added_members,
            unresolved_files: Vec::new(),
            hygiene,
        });
    }

    let final_commit = git::rev_parse_commit(&root, "HEAD")?;
    Ok(IntegrationReport {
        target_branch: request.target_branch.clone(),
        start_commit,
        final_commit,
        outcomes,
        total_cargo_conflicts_resolved,
        hygiene_violations: total_hygiene_violations,
        passed: all_passed,
    })
}
