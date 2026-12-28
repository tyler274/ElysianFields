#![forbid(unsafe_code)]

use crate::{MAX_JSON_FILE_BYTES, WorktreeError, git, read_bounded_utf8};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// Default manifest filename written into the wave's worktree root.
pub const MANIFEST_FILENAME: &str = ".swarm-wave-manifest.json";

/// Default path prefixes that lanes are forbidden from modifying or staging.
pub const DEFAULT_FORBIDDEN_PREFIXES: &[&str] = &["assets/rules/"];

/// Specification for a single parallel agent lane inside a wave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneSpec {
    pub name: String,
    pub branch: String,
    pub owned_paths: Vec<String>,
    #[serde(default)]
    pub cargo_package: Option<String>,
    #[serde(default)]
    pub description: String,
}

/// Input plan describing a wave of parallel git worktrees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveSpec {
    pub wave_id: String,
    pub base_ref: String,
    pub worktree_root: PathBuf,
    pub target_dir_root: PathBuf,
    #[serde(default)]
    pub shared_additive_paths: Vec<String>,
    #[serde(default = "default_forbidden_paths")]
    pub forbidden_paths: Vec<String>,
    pub lanes: Vec<LaneSpec>,
}

fn default_forbidden_paths() -> Vec<String> {
    DEFAULT_FORBIDDEN_PREFIXES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

/// Materialized lane metadata persisted in `.swarm-wave-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneManifest {
    pub name: String,
    pub branch: String,
    pub worktree_path: PathBuf,
    pub cargo_target_dir: PathBuf,
    pub owned_paths: Vec<String>,
    #[serde(default)]
    pub cargo_package: Option<String>,
    #[serde(default)]
    pub description: String,
}

/// Persisted wave manifest written after [`crate::spawn_wave`] provisions worktrees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveManifest {
    pub wave_id: String,
    pub base_ref: String,
    pub base_commit: String,
    pub primary_checkout: PathBuf,
    pub worktree_root: PathBuf,
    pub target_dir_root: PathBuf,
    #[serde(default)]
    pub shared_additive_paths: Vec<String>,
    #[serde(default = "default_forbidden_paths")]
    pub forbidden_paths: Vec<String>,
    pub lanes: Vec<LaneManifest>,
}

impl WaveManifest {
    /// Loads a wave manifest from JSON on disk.
    pub fn load(path: &Path) -> Result<Self, WorktreeError> {
        let raw = read_bounded_utf8(path, MAX_JSON_FILE_BYTES)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Saves a wave manifest as pretty-printed JSON on disk.
    pub fn save(&self, path: &Path) -> Result<(), WorktreeError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| WorktreeError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let body = serde_json::to_string_pretty(self)?;
        std::fs::write(path, format!("{body}\n")).map_err(|source| WorktreeError::Io {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Normalizes a repo-relative path or prefix to forward slashes without leading `./`.
#[must_use]
pub fn normalize_repo_path(raw: &str) -> String {
    let replaced = raw.trim().replace('\\', "/");
    let mut parts = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        parts.push(seg);
    }
    let joined = parts.join("/");
    if replaced.ends_with('/') && !joined.is_empty() {
        format!("{joined}/")
    } else {
        joined
    }
}

/// Returns true if `path` falls under `pattern` (exact file, directory prefix, or simple `*` glob).
#[must_use]
pub fn path_matches_pattern(path: &str, pattern: &str) -> bool {
    let norm_path = normalize_repo_path(path);
    let norm_pat = normalize_repo_path(pattern);
    if norm_pat.is_empty() || norm_path.is_empty() {
        return false;
    }
    if norm_pat.contains('*') {
        return wildcard_match(&norm_path, &norm_pat);
    }
    if let Some(dir) = norm_pat.strip_suffix('/') {
        let trimmed_path = norm_path.trim_end_matches('/');
        return trimmed_path == dir || trimmed_path.starts_with(&format!("{dir}/"));
    }
    let trimmed_path = norm_path.trim_end_matches('/');
    trimmed_path == norm_pat || trimmed_path.starts_with(&format!("{norm_pat}/"))
}

/// Returns true if two ownership patterns can match any common repository path.
#[must_use]
pub fn patterns_overlap(pattern_a: &str, pattern_b: &str) -> bool {
    let a = normalize_repo_path(pattern_a);
    let b = normalize_repo_path(pattern_b);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let a_trim = a.trim_end_matches('/');
    let b_trim = b.trim_end_matches('/');
    if a_trim == b_trim {
        return true;
    }
    if path_matches_pattern(&a, &b) || path_matches_pattern(&b, &a) {
        return true;
    }
    let a_prefix = static_prefix(a_trim);
    let b_prefix = static_prefix(b_trim);
    if (a.contains('*') || b.contains('*'))
        && !a_prefix.is_empty()
        && !b_prefix.is_empty()
        && (a_prefix.starts_with(b_prefix) || b_prefix.starts_with(a_prefix))
    {
        return true;
    }
    false
}

/// Returns true if `path` matches any forbidden path rule.
#[must_use]
pub fn is_forbidden_path(path: &str, forbidden_patterns: &[String]) -> bool {
    forbidden_patterns
        .iter()
        .any(|pat| path_matches_pattern(path, pat))
}

fn static_prefix(pat: &str) -> &str {
    match pat.find('*') {
        Some(idx) => pat[..idx].trim_end_matches('/'),
        None => pat,
    }
}

fn wildcard_match(text: &str, pat: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pat.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == t[ti] || p[pi] == '?') {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(s) = star_idx {
            pi = s + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn is_safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn contains_parent_escape(raw: &str) -> bool {
    raw.replace('\\', "/").split('/').any(|seg| seg == "..")
}

fn is_absolute_or_drive_path(raw: &str) -> bool {
    raw.starts_with('/')
        || raw.starts_with('\\')
        || (raw.len() >= 2 && raw.as_bytes()[1] == b':' && raw.as_bytes()[0].is_ascii_alphabetic())
}

fn is_forbidden_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Validates a [`WaveSpec`] completely before any git or filesystem mutation occurs.
pub fn validate_wave_spec(spec: &WaveSpec, primary_checkout: &Path) -> Result<(), WorktreeError> {
    if spec.wave_id.trim().is_empty()
        || spec
            .wave_id
            .chars()
            .any(|c| c == '\0' || c.is_control() || is_forbidden_format_char(c))
    {
        return Err(WorktreeError::Validation(
            "wave_id must not be empty or contain control/bidi characters".to_string(),
        ));
    }
    git::validate_git_ref(&spec.base_ref)?;
    if spec.lanes.is_empty() {
        return Err(WorktreeError::Validation(
            "wave must declare at least one lane".to_string(),
        ));
    }
    if paths_conflict_with_primary(&spec.worktree_root, primary_checkout) {
        return Err(WorktreeError::Validation(format!(
            "worktree_root '{}' must not equal or sit inside primary checkout '{}'",
            spec.worktree_root.display(),
            primary_checkout.display()
        )));
    }
    if paths_conflict_with_primary(&spec.target_dir_root, primary_checkout) {
        return Err(WorktreeError::Validation(format!(
            "target_dir_root '{}' must not equal or sit inside primary checkout '{}'",
            spec.target_dir_root.display(),
            primary_checkout.display()
        )));
    }

    let mut seen_names = BTreeSet::new();
    let mut seen_branches = BTreeSet::new();
    let shared: Vec<String> = spec
        .shared_additive_paths
        .iter()
        .map(|s| normalize_repo_path(s))
        .collect();

    for lane in &spec.lanes {
        if !is_safe_segment(&lane.name) {
            return Err(WorktreeError::Validation(format!(
                "invalid lane name '{}': must be a safe single path segment",
                lane.name
            )));
        }
        if !seen_names.insert(lane.name.clone()) {
            return Err(WorktreeError::Validation(format!(
                "duplicate lane name '{}'",
                lane.name
            )));
        }
        let trimmed_branch = lane.branch.trim();
        if trimmed_branch.is_empty()
            || trimmed_branch != lane.branch
            || trimmed_branch.starts_with('-')
            || trimmed_branch.starts_with('/')
            || trimmed_branch.ends_with('/')
            || trimmed_branch.ends_with(".lock")
            || lane.branch.contains("//")
            || lane.branch.contains("..")
            || lane.branch.contains("@{")
            || lane
                .branch
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || is_forbidden_format_char(c))
        {
            return Err(WorktreeError::Validation(format!(
                "invalid branch name '{}' for lane '{}'",
                lane.branch, lane.name
            )));
        }
        if !seen_branches.insert(lane.branch.clone()) {
            return Err(WorktreeError::Validation(format!(
                "duplicate branch name '{}' across lanes",
                lane.branch
            )));
        }
        if lane.owned_paths.is_empty() {
            return Err(WorktreeError::Validation(format!(
                "lane '{}' must declare at least one owned_path",
                lane.name
            )));
        }
        for raw_path in &lane.owned_paths {
            if raw_path
                .chars()
                .any(|c| c.is_control() || is_forbidden_format_char(c))
                || is_absolute_or_drive_path(raw_path.trim())
            {
                return Err(WorktreeError::Validation(format!(
                    "lane '{}' owned_path '{}' must be a relative path without control/bidi chars",
                    lane.name, raw_path
                )));
            }
            if contains_parent_escape(raw_path) {
                return Err(WorktreeError::Validation(format!(
                    "lane '{}' owned_path '{}' must not contain '..'",
                    lane.name, raw_path
                )));
            }
            let norm = normalize_repo_path(raw_path);
            if norm.is_empty() {
                return Err(WorktreeError::Validation(format!(
                    "lane '{}' contains an empty owned_path",
                    lane.name
                )));
            }
            if is_forbidden_path(&norm, &spec.forbidden_paths)
                || spec
                    .forbidden_paths
                    .iter()
                    .any(|f| patterns_overlap(&norm, f))
            {
                return Err(WorktreeError::ForbiddenPath {
                    lane: lane.name.clone(),
                    path: norm,
                    reason: "matches wave forbidden_paths policy".to_string(),
                });
            }
        }
    }

    for i in 0..spec.lanes.len() {
        for j in (i + 1)..spec.lanes.len() {
            let lane_a = &spec.lanes[i];
            let lane_b = &spec.lanes[j];
            for path_a in &lane_a.owned_paths {
                let norm_a = normalize_repo_path(path_a);
                if shared.iter().any(|s| path_matches_pattern(&norm_a, s)) {
                    continue;
                }
                for path_b in &lane_b.owned_paths {
                    let norm_b = normalize_repo_path(path_b);
                    if shared.iter().any(|s| path_matches_pattern(&norm_b, s)) {
                        continue;
                    }
                    if patterns_overlap(&norm_a, &norm_b) {
                        return Err(WorktreeError::OwnershipOverlap {
                            lane_a: lane_a.name.clone(),
                            path_a: norm_a,
                            lane_b: lane_b.name.clone(),
                            path_b: norm_b,
                        });
                    }
                }
            }
        }
    }

    Ok(())
}

fn paths_conflict_with_primary(candidate: &Path, primary: &Path) -> bool {
    let norm_primary = normalize_abs_path(primary);
    let norm_candidate = normalize_abs_path(candidate);
    norm_candidate == norm_primary || norm_candidate.starts_with(&norm_primary)
}

fn normalize_abs_path(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    let lexical = collapse_lexical(&abs);
    let mut existing = lexical.as_path();
    let mut tail = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            break;
        };
        existing = parent;
    }
    let mut resolved = std::fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    for seg in tail.into_iter().rev() {
        resolved.push(seg);
    }
    collapse_lexical(&resolved)
}

fn collapse_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
