#![forbid(unsafe_code)]

use crate::WorktreeError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Captured stdout/stderr/exit status of a `git` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs `git` with explicit arguments in `cwd` and returns output even on non-zero exit.
pub fn git_raw(cwd: &Path, args: &[&str]) -> Result<GitOutput, WorktreeError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|source| WorktreeError::Io {
            path: cwd.to_path_buf(),
            source,
        })?;

    Ok(GitOutput {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Runs `git` with explicit arguments in `cwd`, returning trimmed stdout or a structured error.
pub fn git_ok(cwd: &Path, args: &[&str]) -> Result<String, WorktreeError> {
    let out = git_raw(cwd, args)?;
    if out.status != 0 {
        let stderr = if out.stderr.trim().is_empty() {
            out.stdout.trim().to_string()
        } else {
            out.stderr.trim().to_string()
        };
        return Err(WorktreeError::Git {
            command: format!("git {}", args.join(" ")),
            stderr,
        });
    }
    Ok(out.stdout.trim_end_matches(['\r', '\n']).to_string())
}

/// Resolves the canonical repository top-level directory containing `cwd`.
pub fn repo_toplevel(cwd: &Path) -> Result<PathBuf, WorktreeError> {
    let raw = git_ok(cwd, &["rev-parse", "--show-toplevel"])?;
    let path = PathBuf::from(raw.trim());
    std::fs::canonicalize(&path).map_err(|source| WorktreeError::Io { path, source })
}

/// Validates a single git ref/commitish against option injection, control/bidi, and invalid bytes.
pub fn validate_git_ref(rev: &str) -> Result<(), WorktreeError> {
    if rev.is_empty()
        || rev.starts_with('-')
        || rev.contains('\0')
        || rev.contains("..")
        || rev.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
    {
        return Err(WorktreeError::Validation(format!(
            "invalid git ref '{rev}': must be non-empty, not start with '-', and contain no whitespace, control/bidi chars, or '..'"
        )));
    }
    Ok(())
}

/// Resolves a ref/commitish to a full 40-char commit SHA.
pub fn rev_parse_commit(cwd: &Path, rev: &str) -> Result<String, WorktreeError> {
    validate_git_ref(rev)?;
    let spec = format!("{rev}^{{commit}}");
    git_ok(cwd, &["rev-parse", "--verify", &spec])
}

/// Returns the current branch name if not detached, or `None` if HEAD is detached.
pub fn current_branch(cwd: &Path) -> Result<Option<String>, WorktreeError> {
    let out = git_raw(cwd, &["symbolic-ref", "--short", "-q", "HEAD"])?;
    if out.status == 0 {
        let name = out.stdout.trim();
        if name.is_empty() {
            Ok(None)
        } else {
            Ok(Some(name.to_string()))
        }
    } else {
        Ok(None)
    }
}

/// Returns `(ahead, behind)` commit counts of `head` relative to `base`.
pub fn ahead_behind(cwd: &Path, base: &str, head: &str) -> Result<(usize, usize), WorktreeError> {
    validate_git_ref(base)?;
    validate_git_ref(head)?;
    let range = format!("{base}...{head}");
    let out = git_ok(cwd, &["rev-list", "--left-right", "--count", &range])?;
    let mut parts = out.split_whitespace();
    let behind = parts
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let ahead = parts
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    Ok((ahead, behind))
}

/// Returns true if `ancestor` is an ancestor of (or equal to) `descendant`.
pub fn is_ancestor(cwd: &Path, ancestor: &str, descendant: &str) -> Result<bool, WorktreeError> {
    validate_git_ref(ancestor)?;
    validate_git_ref(descendant)?;
    let out = git_raw(cwd, &["merge-base", "--is-ancestor", ancestor, descendant])?;
    match out.status {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(WorktreeError::Git {
            command: format!("git merge-base --is-ancestor {ancestor} {descendant}"),
            stderr: out.stderr.trim().to_string(),
        }),
    }
}

/// Returns true if a local branch exists.
pub fn branch_exists(cwd: &Path, branch: &str) -> Result<bool, WorktreeError> {
    validate_git_ref(branch)?;
    let full = format!("refs/heads/{branch}");
    let out = git_raw(cwd, &["show-ref", "--verify", "--quiet", &full])?;
    Ok(out.status == 0)
}

/// Returns modified/staged/untracked paths from `git status --porcelain=v1 -uall`.
pub fn status_paths(cwd: &Path) -> Result<(Vec<String>, Vec<String>), WorktreeError> {
    let out = git_ok(cwd, &["status", "--porcelain=v1", "-uall"])?;
    let mut dirty = Vec::new();
    let mut untracked = Vec::new();
    for line in out.lines() {
        if line.len() < 4 || !line.is_char_boundary(2) || !line.is_char_boundary(3) {
            continue;
        }
        let code = &line[..2];
        let raw_path = line[3..].trim();
        let path = if let Some((_, rhs)) = raw_path.split_once(" -> ") {
            rhs.trim()
        } else {
            raw_path
        };
        let path = path.trim_matches('"').to_string();
        if code == "??" {
            untracked.push(path);
        } else {
            dirty.push(path);
        }
    }
    Ok((dirty, untracked))
}

/// Returns files changed between `base` and `head` (committed changes).
pub fn diff_name_only(cwd: &Path, base: &str, head: &str) -> Result<Vec<String>, WorktreeError> {
    validate_git_ref(base)?;
    validate_git_ref(head)?;
    let range = format!("{base}..{head}");
    let out = git_ok(cwd, &["diff", "--name-only", &range, "--"])?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect())
}

/// Returns unmerged file paths during a merge conflict.
pub fn unmerged_files(cwd: &Path) -> Result<Vec<String>, WorktreeError> {
    let out = git_ok(cwd, &["diff", "--name-only", "--diff-filter=U"])?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect())
}
