#![forbid(unsafe_code)]

use crate::WorktreeError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Summary of running [`resolve_cargo_toml_conflicts`] on a conflicted `Cargo.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoMergeResult {
    pub content: String,
    pub conflicts_resolved: usize,
    pub added_members: Vec<String>,
    pub unresolved_conflicts: usize,
}

/// Automatically resolves additive diff3 (or 2-way) git conflict markers inside
/// `[workspace] members = [ ... ]` without losing any crate entry.
///
/// Conflicts outside `[workspace] members` or containing non-literal entries are
/// left untouched and reported via `unresolved_conflicts` (or `Err`).
pub fn resolve_cargo_toml_conflicts(content: &str) -> Result<CargoMergeResult, WorktreeError> {
    let line_ending = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines: Vec<&str> = content.split(line_ending).collect();
    let had_trailing_newline = content.ends_with('\n');

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
    let mut added_members: Vec<String> = Vec::new();
    let mut conflicts_resolved = 0usize;
    let mut unresolved_conflicts = 0usize;

    let mut in_workspace = false;
    let mut in_members_array = false;
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.starts_with('[') && !trimmed.starts_with("[[") && !in_members_array {
            in_workspace = trimmed == "[workspace]";
        }
        if in_workspace && !in_members_array && is_members_open(trimmed) {
            in_members_array = true;
            if trimmed.contains(']') {
                // Single-line members array.
                in_members_array = false;
            }
            out_lines.push(line.to_string());
            i += 1;
            continue;
        }

        if trimmed.starts_with("<<<<<<<") {
            let block = parse_conflict_block(&lines, i)?;
            if in_workspace
                && in_members_array
                && let Some((merged_lines, newly_added)) =
                    merge_member_lines(&block.ours, block.base.as_deref(), &block.theirs)
            {
                out_lines.extend(merged_lines);
                added_members.extend(newly_added);
                conflicts_resolved += 1;
                i = block.end_idx + 1;
                continue;
            }
            unresolved_conflicts += 1;
            for line_raw in &lines[i..=block.end_idx] {
                out_lines.push((*line_raw).to_string());
            }
            i = block.end_idx + 1;
            continue;
        }

        if in_members_array && trimmed.starts_with(']') {
            in_members_array = false;
        }
        out_lines.push(line.to_string());
        i += 1;
    }

    let mut merged = out_lines.join(line_ending);
    if had_trailing_newline && !merged.ends_with('\n') {
        merged.push_str(line_ending);
    }

    if unresolved_conflicts > 0 {
        return Err(WorktreeError::CargoMerge(format!(
            "{unresolved_conflicts} conflict block(s) outside [workspace] members or non-additive"
        )));
    }

    Ok(CargoMergeResult {
        content: merged,
        conflicts_resolved,
        added_members,
        unresolved_conflicts,
    })
}

struct ConflictBlock<'a> {
    ours: Vec<&'a str>,
    base: Option<Vec<&'a str>>,
    theirs: Vec<&'a str>,
    end_idx: usize,
}

fn parse_conflict_block<'a>(
    lines: &[&'a str],
    start: usize,
) -> Result<ConflictBlock<'a>, WorktreeError> {
    let mut ours = Vec::new();
    let mut base: Option<Vec<&'a str>> = None;
    let mut theirs = Vec::new();

    #[derive(Clone, Copy)]
    enum Section {
        Ours,
        Base,
        Theirs,
    }
    let mut section = Section::Ours;
    let mut idx = start + 1;

    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("|||||||") {
            if !matches!(section, Section::Ours) {
                return Err(WorktreeError::CargoMerge(
                    "out-of-order diff3 base conflict marker in Cargo.toml".to_string(),
                ));
            }
            section = Section::Base;
            base = Some(Vec::new());
            idx += 1;
            continue;
        }
        if trimmed.starts_with("=======") {
            if !matches!(section, Section::Ours | Section::Base) {
                return Err(WorktreeError::CargoMerge(
                    "out-of-order conflict separator marker in Cargo.toml".to_string(),
                ));
            }
            section = Section::Theirs;
            idx += 1;
            continue;
        }
        if trimmed.starts_with(">>>>>>>") {
            return Ok(ConflictBlock {
                ours,
                base,
                theirs,
                end_idx: idx,
            });
        }
        match section {
            Section::Ours => ours.push(lines[idx]),
            Section::Base => {
                if let Some(ref mut b) = base {
                    b.push(lines[idx]);
                }
            }
            Section::Theirs => theirs.push(lines[idx]),
        }
        idx += 1;
    }

    Err(WorktreeError::CargoMerge(
        "unterminated git conflict marker in Cargo.toml".to_string(),
    ))
}

fn is_members_open(trimmed: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix("members") else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return false;
    };
    rest.trim_start().starts_with('[')
}

fn merge_member_lines(
    ours: &[&str],
    base: Option<&[&str]>,
    theirs: &[&str],
) -> Option<(Vec<String>, Vec<String>)> {
    let ours_parsed = parse_member_entries(ours)?;
    let theirs_parsed = parse_member_entries(theirs)?;
    let base_parsed = match base {
        Some(lines) => Some(parse_member_entries(lines)?),
        None => None,
    };

    let indent = detect_indent(ours)
        .or_else(|| detect_indent(theirs))
        .unwrap_or("    ");

    let base_set: BTreeSet<String> = base_parsed
        .as_ref()
        .map(|v| v.iter().cloned().collect())
        .unwrap_or_default();
    let ours_set: BTreeSet<String> = ours_parsed.iter().cloned().collect();
    let theirs_set: BTreeSet<String> = theirs_parsed.iter().cloned().collect();

    let mut result_entries: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut newly_added: Vec<String> = Vec::new();

    for entry in &ours_parsed {
        let deleted_by_theirs =
            base_parsed.is_some() && base_set.contains(entry) && !theirs_set.contains(entry);
        if !deleted_by_theirs && seen.insert(entry.clone()) {
            result_entries.push(entry.clone());
        }
    }

    for entry in &theirs_parsed {
        let deleted_by_ours =
            base_parsed.is_some() && base_set.contains(entry) && !ours_set.contains(entry);
        if !deleted_by_ours && seen.insert(entry.clone()) {
            result_entries.push(entry.clone());
            newly_added.push(entry.clone());
        }
    }

    let formatted = result_entries
        .into_iter()
        .map(|entry| format!("{indent}\"{entry}\","))
        .collect();

    Some((formatted, newly_added))
}

fn parse_member_entries(lines: &[&str]) -> Option<Vec<String>> {
    let mut entries = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let without_comma = trimmed.strip_suffix(',').unwrap_or(trimmed).trim();
        let inner = without_comma.strip_prefix('"')?.strip_suffix('"')?;
        if inner.is_empty()
            || inner.contains('"')
            || inner.contains('[')
            || inner.contains(']')
            || inner.contains('\\')
            || inner.chars().any(char::is_control)
        {
            return None;
        }
        entries.push(inner.to_string());
    }
    Some(entries)
}

fn detect_indent<'a>(lines: &[&'a str]) -> Option<&'a str> {
    for line in lines {
        if !line.trim().is_empty() {
            let trimmed_len = line.trim_start().len();
            return Some(&line[..line.len() - trimmed_len]);
        }
    }
    None
}
