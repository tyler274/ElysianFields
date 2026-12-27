#![forbid(unsafe_code)]

use crate::manifest::{normalize_repo_path, path_matches_pattern};
use crate::{WorktreeError, git, read_bounded_utf8};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Maximum JSON byte size accepted for a clean-room policy file (1 MiB).
pub const MAX_POLICY_JSON_BYTES: u64 = 1024 * 1024;
/// Maximum file byte size read by [`scan_files`] (16 MiB).
pub const MAX_HYGIENE_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// A single banned-token rule for the clean-room hygiene scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanRoomRule {
    pub id: String,
    pub pattern: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub description: String,
}

/// Configurable policy governing clean-room hygiene scans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanRoomPolicy {
    #[serde(default)]
    pub rules: Vec<CleanRoomRule>,
    #[serde(default)]
    pub allowlist_paths: Vec<String>,
    #[serde(default = "default_scan_extensions")]
    pub scan_extensions: Vec<String>,
}

fn default_scan_extensions() -> Vec<String> {
    vec![
        "rs".to_string(),
        "toml".to_string(),
        "md".to_string(),
        "txt".to_string(),
        "json".to_string(),
        "yaml".to_string(),
        "yml".to_string(),
    ]
}

impl Default for CleanRoomPolicy {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            allowlist_paths: Vec::new(),
            scan_extensions: default_scan_extensions(),
        }
    }
}

impl CleanRoomPolicy {
    /// Loads a [`CleanRoomPolicy`] from a JSON file on disk.
    pub fn load(path: &Path) -> Result<Self, WorktreeError> {
        let raw = read_bounded_utf8(path, MAX_POLICY_JSON_BYTES)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Adds a case-insensitive literal banned-token rule.
    pub fn add_banned_token(&mut self, pattern: impl Into<String>) {
        let pattern = pattern.into();
        let id = format!("rule-{}", self.rules.len() + 1);
        self.rules.push(CleanRoomRule {
            id,
            pattern,
            case_sensitive: false,
            description: "configured banned token".to_string(),
        });
    }

    /// Returns true if `rel_path` should be skipped due to allowlist or extension filter.
    #[must_use]
    pub fn should_skip_path(&self, rel_path: &str) -> bool {
        let norm = normalize_repo_path(rel_path);
        if self
            .allowlist_paths
            .iter()
            .any(|allow| path_matches_pattern(&norm, allow))
        {
            return true;
        }
        if self.scan_extensions.is_empty() {
            return false;
        }
        match Path::new(&norm).extension().and_then(|e| e.to_str()) {
            Some(ext) => !self
                .scan_extensions
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(ext)),
            None => true,
        }
    }
}

/// Single rule match detected during hygiene scanning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneViolation {
    pub file: String,
    pub line: usize,
    pub rule_id: String,
    pub matched_pattern: String,
    pub excerpt: String,
}

/// Outcome of scanning a file set or diff against a [`CleanRoomPolicy`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneReport {
    pub scanned_files: usize,
    pub skipped_files: usize,
    pub violations: Vec<HygieneViolation>,
    pub passed: bool,
}

/// Scans an in-memory text buffer belonging to `file_label` against `policy`.
#[must_use]
pub fn scan_text(
    file_label: &str,
    content: &str,
    policy: &CleanRoomPolicy,
) -> Vec<HygieneViolation> {
    if policy.should_skip_path(file_label) {
        return Vec::new();
    }
    let mut violations = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        check_line(file_label, idx + 1, line, policy, &mut violations);
    }
    violations
}

/// Scans the given repository-relative files on disk under `root` against `policy`.
pub fn scan_files(
    root: &Path,
    rel_paths: &[String],
    policy: &CleanRoomPolicy,
) -> Result<HygieneReport, WorktreeError> {
    let mut scanned_files = 0usize;
    let mut skipped_files = 0usize;
    let mut violations = Vec::new();

    let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    for rel in rel_paths {
        if rel.contains('\0')
            || rel.starts_with('/')
            || rel.starts_with('\\')
            || (rel.len() >= 2
                && rel.as_bytes()[1] == b':'
                && rel.as_bytes()[0].is_ascii_alphabetic())
            || rel.replace('\\', "/").split('/').any(|seg| seg == "..")
        {
            return Err(WorktreeError::Validation(format!(
                "refusing to scan unsafe or escaping path '{rel}'"
            )));
        }
        if policy.should_skip_path(rel) {
            skipped_files += 1;
            continue;
        }
        let full = root.join(rel);
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            skipped_files += 1;
            continue;
        };
        if !meta.is_file() {
            skipped_files += 1;
            continue;
        }
        let full_canon = std::fs::canonicalize(&full).map_err(|source| WorktreeError::Io {
            path: full.clone(),
            source,
        })?;
        if !full_canon.starts_with(&root_canon) {
            return Err(WorktreeError::Validation(format!(
                "refusing to scan path escaping root: '{rel}'"
            )));
        }
        if meta.len() > MAX_HYGIENE_FILE_BYTES {
            return Err(WorktreeError::Validation(format!(
                "file '{rel}' exceeds max hygiene scan size of {MAX_HYGIENE_FILE_BYTES} bytes"
            )));
        }
        let bytes = std::fs::read(&full).map_err(|source| WorktreeError::Io {
            path: full.clone(),
            source,
        })?;
        let text = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => {
                skipped_files += 1;
                continue;
            }
        };
        scanned_files += 1;
        violations.extend(scan_text(rel, &text, policy));
    }

    let passed = violations.is_empty();
    Ok(HygieneReport {
        scanned_files,
        skipped_files,
        violations,
        passed,
    })
}

/// Scans only added lines in `git diff --unified=0 <base>..<head>` (or staged when `head` is `None`).
pub fn scan_diff_added_lines(
    repo_path: &Path,
    base: &str,
    head: Option<&str>,
    policy: &CleanRoomPolicy,
) -> Result<HygieneReport, WorktreeError> {
    git::validate_git_ref(base)?;
    let diff = match head {
        Some(h) => {
            git::validate_git_ref(h)?;
            let range = format!("{base}..{h}");
            git::git_ok(
                repo_path,
                &["diff", "--unified=0", "--no-color", &range, "--"],
            )?
        }
        None => git::git_ok(
            repo_path,
            &["diff", "--cached", "--unified=0", "--no-color"],
        )?,
    };

    let mut current_file: Option<String> = None;
    let mut current_line = 0usize;
    let mut skip_current = false;
    let mut scanned_set = std::collections::BTreeSet::new();
    let mut skipped_set = std::collections::BTreeSet::new();
    let mut violations = Vec::new();

    for raw in diff.lines() {
        if let Some(target) = raw.strip_prefix("+++ b/") {
            let norm = normalize_repo_path(target);
            skip_current = policy.should_skip_path(&norm);
            if skip_current {
                skipped_set.insert(norm.clone());
            } else {
                scanned_set.insert(norm.clone());
            }
            current_file = Some(norm);
            current_line = 0;
            continue;
        }
        if raw.starts_with("+++ /dev/null") {
            current_file = None;
            skip_current = true;
            continue;
        }
        if let Some(hunk) = raw.strip_prefix("@@ ") {
            current_line = parse_hunk_new_start(hunk).unwrap_or(0);
            continue;
        }
        if let Some(added) = raw.strip_prefix('+') {
            if !skip_current && let Some(ref file) = current_file {
                check_line(file, current_line, added, policy, &mut violations);
            }
            current_line = current_line.saturating_add(1);
        }
    }

    let passed = violations.is_empty();
    Ok(HygieneReport {
        scanned_files: scanned_set.len(),
        skipped_files: skipped_set.len(),
        violations,
        passed,
    })
}

fn check_line(
    file: &str,
    line_no: usize,
    line: &str,
    policy: &CleanRoomPolicy,
    violations: &mut Vec<HygieneViolation>,
) {
    let lower_line = line.to_ascii_lowercase();
    for rule in &policy.rules {
        if rule.pattern.is_empty() {
            continue;
        }
        let matched = if rule.case_sensitive {
            line.contains(&rule.pattern)
        } else {
            lower_line.contains(&rule.pattern.to_ascii_lowercase())
        };
        if matched {
            violations.push(HygieneViolation {
                file: file.to_string(),
                line: line_no,
                rule_id: rule.id.clone(),
                matched_pattern: rule.pattern.clone(),
                excerpt: line.trim().chars().take(120).collect(),
            });
        }
    }
}

fn parse_hunk_new_start(hunk_rest: &str) -> Option<usize> {
    let plus_part = hunk_rest.split_whitespace().find(|p| p.starts_with('+'))?;
    let num_part = plus_part.trim_start_matches('+');
    let start_str = num_part.split(',').next()?;
    start_str.parse::<usize>().ok()
}
