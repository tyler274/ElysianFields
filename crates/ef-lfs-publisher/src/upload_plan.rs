//! Pure argv `git lfs` upload plan emitter (zero subprocess execution, zero auto-push).

use serde::{Deserialize, Serialize};

use crate::LfsPublishError;
use crate::pack_index::LfsDeltaPlan;
use crate::promoter::validate_set_slug;

/// Single argv-encoded Git invocation emitted for operator review or external execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLfsStep {
    /// Executable name (always `"git"`).
    pub program: String,
    /// Validated positional and flag arguments passed directly without shell interpretation.
    pub args: Vec<String>,
    /// Human-readable summary of what the step inspects or stages.
    pub description: String,
}

/// Ordered Git-LFS staging and upload plan derived from an [`LfsDeltaPlan`].
///
/// This type is pure data: building a plan never spawns a subprocess or pushes to a remote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsUploadPlan {
    /// Validated target set slug.
    pub set_slug: String,
    /// Validated Git remote name.
    pub remote_name: String,
    /// Validated Git branch name.
    pub branch_name: String,
    /// Ordered argv-only `git` commands.
    pub steps: Vec<GitLfsStep>,
    /// `true` when no new or modified LFS OIDs exist and only dry-run/inspection steps are emitted.
    pub dry_run_only: bool,
    /// Total unique LFS bytes scheduled for upload.
    pub bytes_to_upload: u64,
}

/// Builds a validated, argv-only [`LfsUploadPlan`] for `set_slug` targeting `remote`/`branch`.
///
/// Rejects shell metacharacters, whitespace, control characters, leading `-`, and traversal
/// patterns in `set_slug`, `remote`, and `branch`. Never executes any command.
pub fn build_lfs_upload_plan(
    delta: &LfsDeltaPlan,
    set_slug: &str,
    remote: &str,
    branch: &str,
) -> Result<LfsUploadPlan, LfsPublishError> {
    validate_set_slug(set_slug)?;
    validate_remote_name(remote)?;
    validate_branch_name(branch)?;

    let stage_dir = format!("assets/generated_cards/{set_slug}");
    let pending_oids = delta
        .added_oids
        .len()
        .saturating_add(delta.changed_oids.len());
    let has_uploads = pending_oids > 0;
    let has_stage_changes = has_uploads || !delta.removed_paths.is_empty();

    let mut steps = vec![
        GitLfsStep {
            program: "git".to_owned(),
            args: vec![
                "lfs".to_owned(),
                "ls-files".to_owned(),
                "--long".to_owned(),
                format!("--include={stage_dir}/**"),
            ],
            description: format!("Inspect currently tracked Git-LFS OIDs under {stage_dir}"),
        },
        GitLfsStep {
            program: "git".to_owned(),
            args: vec!["lfs".to_owned(), "track".to_owned()],
            description: "List active .gitattributes Git-LFS tracking patterns for verification"
                .to_owned(),
        },
    ];

    if has_stage_changes {
        steps.push(GitLfsStep {
            program: "git".to_owned(),
            args: vec!["add".to_owned(), "--".to_owned(), stage_dir.clone()],
            description: format!("Stage promoted assets and pointer updates under {stage_dir}"),
        });
    }

    steps.push(GitLfsStep {
        program: "git".to_owned(),
        args: vec![
            "lfs".to_owned(),
            "push".to_owned(),
            "--dry-run".to_owned(),
            remote.to_owned(),
            branch.to_owned(),
        ],
        description: format!(
            "Dry-run LFS upload to {remote}/{branch} ({pending_oids} OIDs, {} bytes)",
            delta.bytes_to_upload
        ),
    });

    if has_uploads {
        steps.push(GitLfsStep {
            program: "git".to_owned(),
            args: vec![
                "lfs".to_owned(),
                "push".to_owned(),
                remote.to_owned(),
                branch.to_owned(),
            ],
            description: format!(
                "Manual operator upload of {pending_oids} unique LFS OIDs ({} bytes) to {remote}/{branch}",
                delta.bytes_to_upload
            ),
        });
    }

    Ok(LfsUploadPlan {
        set_slug: set_slug.to_owned(),
        remote_name: remote.to_owned(),
        branch_name: branch.to_owned(),
        steps,
        dry_run_only: !has_uploads,
        bytes_to_upload: delta.bytes_to_upload,
    })
}

fn validate_remote_name(remote: &str) -> Result<(), LfsPublishError> {
    validate_common_git_token("remote", remote)?;
    if remote == "." || remote.ends_with('.') {
        return Err(LfsPublishError::InvalidGitRef {
            field: "remote",
            value: remote.to_owned(),
            reason: "remote name must not be `.` or end with `.`".to_owned(),
        });
    }
    if !remote
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
    {
        return Err(LfsPublishError::InvalidGitRef {
            field: "remote",
            value: remote.to_owned(),
            reason: "remote name may only contain ASCII alphanumerics, `.`, `_`, and `-`"
                .to_owned(),
        });
    }
    Ok(())
}

fn validate_branch_name(branch: &str) -> Result<(), LfsPublishError> {
    validate_common_git_token("branch", branch)?;
    if branch.starts_with('/') || branch.ends_with('/') || branch.contains("//") {
        return Err(LfsPublishError::InvalidGitRef {
            field: "branch",
            value: branch.to_owned(),
            reason: "branch name must not have leading, trailing, or consecutive `/`".to_owned(),
        });
    }
    if branch.split('/').any(|seg| {
        seg.is_empty()
            || seg == "."
            || seg.starts_with('.')
            || seg.ends_with('.')
            || seg.ends_with(".lock")
    }) {
        return Err(LfsPublishError::InvalidGitRef {
            field: "branch",
            value: branch.to_owned(),
            reason: "branch path segments must not start with `.` or end with `.` or `.lock`"
                .to_owned(),
        });
    }
    if !branch
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/'))
    {
        return Err(LfsPublishError::InvalidGitRef {
            field: "branch",
            value: branch.to_owned(),
            reason: "branch name may only contain ASCII alphanumerics, `.`, `_`, `-`, and `/`"
                .to_owned(),
        });
    }
    Ok(())
}

fn validate_common_git_token(field: &'static str, value: &str) -> Result<(), LfsPublishError> {
    if value.is_empty() {
        return Err(LfsPublishError::InvalidGitRef {
            field,
            value: value.to_owned(),
            reason: format!("{field} must not be empty"),
        });
    }
    if value.starts_with('-') {
        return Err(LfsPublishError::InvalidGitRef {
            field,
            value: value.to_owned(),
            reason: format!("{field} must not start with `-`"),
        });
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(LfsPublishError::InvalidGitRef {
            field,
            value: value.to_owned(),
            reason: format!("{field} must not contain whitespace or control characters"),
        });
    }
    if value.contains("..") {
        return Err(LfsPublishError::InvalidGitRef {
            field,
            value: value.to_owned(),
            reason: format!("{field} must not contain `..`"),
        });
    }
    Ok(())
}
