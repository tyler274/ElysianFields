//! Pure-Rust FIPS 180-4 SHA-256, `.gitattributes` LFS rule matching, and binary asset auditor.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::ImporterError;
use crate::hash::Fnv1a64;

const LFS_POINTER_VERSION_LINE: &str = "version https://git-lfs.github.com/spec/v1\n";

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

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

/// Computes the lowercase hexadecimal FIPS 180-4 SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(bytes.len() + 9 + (64 - (bytes.len() + 9) % 64) % 64);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while (padded.len() + 8) % 64 != 0 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.as_chunks::<64>().0 {
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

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
    collect_files_recursive(dir, &mut file_paths)?;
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

fn collect_files_recursive(
    dir: &Path,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), ImporterError> {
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
            collect_files_recursive(&path, out)?;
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
    match (pat.first(), path.first()) {
        (None, None) => true,
        (Some(&"**"), _) => {
            // `**` may match zero directories or consume one path segment and retry.
            match_segments(&pat[1..], path) || (!path.is_empty() && match_segments(pat, &path[1..]))
        }
        (Some(p), Some(s)) => glob_match_segment(p, s) && match_segments(&pat[1..], &path[1..]),
        _ => false,
    }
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
