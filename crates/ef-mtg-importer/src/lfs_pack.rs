//! Pure-Rust FIPS 180-4 SHA-256, `.gitattributes` LFS rule matching, and binary asset auditor.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::ImporterError;
use crate::hash::Fnv1a64;

const LFS_POINTER_VERSION_LINE: &str = "version https://git-lfs.github.com/spec/v1\n";

const BINARY_EXTENSIONS: &[&str] = &[
    "png",
    "jpg",
    "jpeg",
    "webp",
    "ktx2",
    "dds",
    "glb",
    "vrm",
    "wav",
    "ogg",
    "flac",
    "mp4",
    "webm",
    "bin",
    "wasm",
    "onnx",
    "safetensors",
    "zip",
    "tar",
    "gz",
    "zst",
];

/// Canonical `.gitattributes` policy tracking generated card/media binaries under Git-LFS.
#[must_use]
pub const fn canonical_gitattributes() -> &'static str {
    "\
assets/generated_cards/**/*.png filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.jpg filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.jpeg filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.webp filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.ktx2 filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.glb filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.vrm filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.wav filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.ogg filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.flac filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.mp4 filter=lfs diff=lfs merge=lfs -text
assets/generated_cards/**/*.webm filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.png filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.jpg filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.jpeg filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.webp filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.ktx2 filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.glb filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.vrm filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.wav filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.ogg filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.flac filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.mp4 filter=lfs diff=lfs merge=lfs -text
assets/cards/**/*.webm filter=lfs diff=lfs merge=lfs -text
*.svg -filter text eol=lf
*.json -filter text eol=lf
*.toml -filter text eol=lf
*.md -filter text eol=lf
*.txt -filter text eol=lf
"
}

/// Parsed `.gitattributes` rule controlling whether a matching path uses Git-LFS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsRule {
    /// Glob pattern copied from the first token of a `.gitattributes` line.
    pub pattern: String,
    /// `true` for `filter=lfs`, `false` for `-filter` / `!filter` negation rules.
    pub tracks_lfs: bool,
}

/// Audit record emitted for a single file discovered beneath the audited directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsAssetEntry {
    /// POSIX-normalized path relative to `root_dir` (or prefixed with `virtual_prefix`).
    pub relative_path: String,
    /// File length in bytes.
    pub size_bytes: u64,
    /// Lowercase hexadecimal SHA-256 digest of the file contents.
    pub sha256_hex: String,
    /// Formatted Git-LFS v1 pointer text when tracked by LFS.
    pub lfs_pointer_text: Option<String>,
    /// Whether the `.gitattributes` rules route this path through Git-LFS.
    pub tracked_by_lfs: bool,
    /// Whether the file either is already LFS-tracked or must be tracked due to size/binary content.
    pub requires_lfs: bool,
}

/// Aggregate audit result verifying binary asset hygiene against a `.gitattributes` ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsAuditReport {
    /// Display string of the audited root directory.
    pub root_dir: String,
    /// Total number of files inspected.
    pub total_files: usize,
    /// Number of files matched by a `filter=lfs` rule.
    pub lfs_tracked_files: usize,
    /// Number of files not routed through Git-LFS.
    pub plain_text_files: usize,
    /// Paths of large binary files missing an LFS tracking rule.
    pub untracked_large_binaries: Vec<String>,
    /// Sum of `size_bytes` across all LFS-tracked files.
    pub total_lfs_bytes: u64,
    /// Deterministic sorted per-file audit entries.
    pub entries: Vec<LfsAssetEntry>,
    /// `true` when `untracked_large_binaries` is empty.
    pub passed: bool,
    /// Deterministic FNV-1a 64-bit hash over the sorted manifest entries.
    pub manifest_hash: u64,
}

/// Canonical FIPS 180-4 SHA-256 hex digest re-exported from `ef-core`.
pub use ef_core::digest::sha256_hex;

/// Formats a Git-LFS v1 pointer file body for a file with the given SHA-256 hex digest and size.
#[must_use]
pub fn format_lfs_pointer(sha256: &str, size_bytes: u64) -> String {
    format!("{LFS_POINTER_VERSION_LINE}oid sha256:{sha256}\nsize {size_bytes}\n")
}

/// Parses `.gitattributes` lines containing `filter=lfs` or negation (`-filter` / `!filter`) rules.
#[must_use]
pub fn parse_gitattributes(content: &str) -> Vec<LfsRule> {
    let mut rules = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(pattern) = parts.next() else {
            continue;
        };
        let mut decision: Option<bool> = None;
        for attr in parts {
            if attr == "filter=lfs" {
                decision = Some(true);
            } else if attr == "-filter" || attr == "!filter" {
                decision = Some(false);
            }
        }
        if let Some(tracks_lfs) = decision {
            rules.push(LfsRule {
                pattern: pattern.to_owned(),
                tracks_lfs,
            });
        }
    }
    rules
}

/// Returns `true` when the last matching rule in `rules` routes `relative_path` through Git-LFS.
#[must_use]
pub fn is_path_lfs_tracked(relative_path: &str, rules: &[LfsRule]) -> bool {
    let normalized = relative_path.trim_start_matches("./").replace('\\', "/");
    let mut tracked = false;
    for rule in rules {
        if gitattributes_pattern_matches(&rule.pattern, &normalized) {
            tracked = rule.tracks_lfs;
        }
    }
    tracked
}

/// Audits `dir` directly against `gitattributes`, failing closed on untracked large binaries.
pub fn audit_lfs_directory(
    dir: &Path,
    gitattributes: &str,
    max_non_lfs_bytes: u64,
) -> Result<LfsAuditReport, ImporterError> {
    audit_lfs_directory_with_prefix(dir, "", gitattributes, max_non_lfs_bytes)
}

/// Audits `dir` while prepending `virtual_prefix` to relative paths before matching `.gitattributes`.
///
/// Useful for auditing a staged directory (for example, `dist/card_assets/penacony`) against
/// repository-root rules targeting `assets/generated_cards/penacony/**`.
pub fn audit_lfs_directory_with_prefix(
    dir: &Path,
    virtual_prefix: &str,
    gitattributes: &str,
    max_non_lfs_bytes: u64,
) -> Result<LfsAuditReport, ImporterError> {
    let rules = parse_gitattributes(gitattributes);
    let mut file_paths = Vec::new();
    collect_files_recursive(dir, 0, &mut file_paths)?;
    file_paths.sort();

    let clean_prefix = virtual_prefix.trim_matches('/').replace('\\', "/");
    let mut entries = Vec::with_capacity(file_paths.len());
    let mut untracked_large_binaries = Vec::new();
    let mut lfs_tracked_files = 0usize;
    let mut plain_text_files = 0usize;
    let mut total_lfs_bytes = 0u64;

    for path in file_paths {
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let match_path = if clean_prefix.is_empty() {
            rel
        } else {
            format!("{clean_prefix}/{rel}")
        };
        let bytes = fs::read(&path).map_err(|source| ImporterError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let size_bytes = bytes.len() as u64;
        let digest = sha256_hex(&bytes);
        let tracked_by_lfs = is_path_lfs_tracked(&match_path, &rules);
        let is_binary = is_likely_binary(&match_path, &bytes);
        let requires_lfs = tracked_by_lfs || (size_bytes > max_non_lfs_bytes && is_binary);

        let lfs_pointer_text = if tracked_by_lfs {
            lfs_tracked_files += 1;
            total_lfs_bytes = total_lfs_bytes.saturating_add(size_bytes);
            Some(format_lfs_pointer(&digest, size_bytes))
        } else {
            plain_text_files += 1;
            if requires_lfs {
                untracked_large_binaries.push(match_path.clone());
            }
            None
        };

        entries.push(LfsAssetEntry {
            relative_path: match_path,
            size_bytes,
            sha256_hex: digest,
            lfs_pointer_text,
            tracked_by_lfs,
            requires_lfs,
        });
    }

    entries.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    untracked_large_binaries.sort();

    let mut hasher = Fnv1a64::new();
    hasher.write_usize(entries.len());
    for entry in &entries {
        hasher.write_str(&entry.relative_path);
        hasher.write_u64(entry.size_bytes);
        hasher.write_str(&entry.sha256_hex);
        hasher.write_bytes(&[u8::from(entry.tracked_by_lfs), u8::from(entry.requires_lfs)]);
    }

    let passed = untracked_large_binaries.is_empty();
    Ok(LfsAuditReport {
        root_dir: dir.display().to_string(),
        total_files: entries.len(),
        lfs_tracked_files,
        plain_text_files,
        untracked_large_binaries,
        total_lfs_bytes,
        entries,
        passed,
        manifest_hash: hasher.finish(),
    })
}

const MAX_LFS_DIR_DEPTH: usize = 64;

fn collect_files_recursive(
    dir: &Path,
    depth: usize,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), ImporterError> {
    if depth > MAX_LFS_DIR_DEPTH {
        return Err(ImporterError::Io {
            path: dir.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "directory recursion depth exceeds maximum of 64",
            ),
        });
    }
    let entries = fs::read_dir(dir).map_err(|source| ImporterError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    for item in entries {
        let entry = item.map_err(|source| ImporterError::Io {
            path: dir.display().to_string(),
            source,
        })?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|source| ImporterError::Io {
            path: path.display().to_string(),
            source,
        })?;
        if file_type.is_dir() {
            collect_files_recursive(&path, depth.saturating_add(1), out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn is_likely_binary(path: &str, bytes: &[u8]) -> bool {
    if let Some((_, ext)) = path.rsplit_once('.')
        && BINARY_EXTENSIONS
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(ext))
    {
        return true;
    }
    bytes.contains(&0) || std::str::from_utf8(bytes).is_err()
}

fn gitattributes_pattern_matches(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim_start_matches('/').replace('\\', "/");
    if !pat.contains('/') {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        return glob_match_segment(&pat, file_name);
    }

    let pat_segs: Vec<&str> = pat.split('/').collect();
    let path_segs: Vec<&str> = path.split('/').collect();
    match_segments(&pat_segs, &path_segs)
}

fn match_segments(pat: &[&str], path: &[&str]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut match_si = 0usize;

    while si < path.len() {
        if pi < pat.len() && pat[pi] == "**" {
            star_pi = Some(pi);
            match_si = si;
            pi += 1;
        } else if pi < pat.len() && glob_match_segment(pat[pi], path[si]) {
            pi += 1;
            si += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            match_si += 1;
            si = match_si;
        } else {
            return false;
        }
    }

    while pi < pat.len() && pat[pi] == "**" {
        pi += 1;
    }

    pi == pat.len()
}

fn glob_match_segment(pattern: &str, text: &str) -> bool {
    let pat = pattern.as_bytes();
    let txt = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < txt.len() {
        if pi < pat.len() && (pat[pi] == b'?' || pat[pi] == txt[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pat.len() && pat[pi] == b'*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < pat.len() && pat[pi] == b'*' {
        pi += 1;
    }

    pi == pat.len()
}
