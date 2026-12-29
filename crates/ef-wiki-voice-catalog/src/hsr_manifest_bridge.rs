//! Read-only bridge for auditing `hsr_by_brando` `audio/cast_manifest.yaml`
//! files without external YAML dependencies, plus clean-room Commercial
//! onboarding stubs for newly hydrated speakers.
//!
//! All parsing and auditing routines operate purely in memory (no filesystem
//! or network I/O), keep `#![forbid(unsafe_code)]`, remain `wasm32`-clean, and
//! emit pure-ASCII spoiler-scrubbed diagnostics.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::{
    AuditFinding, AuditSeverity, COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME,
    COMMERCIAL_FALLBACK_NARRATOR_UUID, VoiceCastEntry, VoiceCatalogManifest, VoiceSourceKind,
};
use crate::sources::WikiFranchise;
use crate::to_ascii_display;

/// ASCII byte sequence for the restricted v4.x frame-narrator alias.
/// Stored as bytes so no literal spoiler string appears in source, docs, or tests.
const FORBIDDEN_SPOILER_BYTES: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];

/// Replacement token emitted whenever a spoiler-firewall string is encountered.
const SPOILER_REDACTED_MARKER: &str = "[REDACTED]";

/// Errors returned by the minimal read-only `cast_manifest.yaml` subset parser.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum HsrManifestParseError {
    /// Input YAML omitted the required top-level `cast:` mapping.
    #[error("cast_manifest.yaml is missing top-level 'cast:' mapping")]
    MissingCastSection,

    /// Input YAML contained a malformed line in the expected subset.
    #[error("cast_manifest.yaml parse error at line {line}: {message}")]
    InvalidLine {
        /// 1-indexed source line number.
        line: usize,
        /// Pure-ASCII, spoiler-scrubbed diagnostic message.
        message: String,
    },

    /// Input YAML contained an invalid boolean value for `non_commercial_only`.
    #[error("cast_manifest.yaml line {line}: invalid boolean '{value}' for field '{field}'")]
    InvalidBoolean {
        /// 1-indexed source line number.
        line: usize,
        /// Field name containing the invalid value.
        field: String,
        /// Pure-ASCII, spoiler-scrubbed raw value.
        value: String,
    },
}

/// Voice origin classification used in `hsr_by_brando` `cast_manifest.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrVoiceType {
    /// Voice profile cloned from third-party wiki `.ogg` / WAV clips.
    Cloned,
    /// Commercially safe synthesized voice driven by an OmniVoice `design_prompt`.
    Design,
    /// Built-in or licensed preset voice profile.
    Preset,
    /// Unrecognized `voice_type` value retained for audit reporting.
    Other(String),
}

impl HsrVoiceType {
    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cloned" => Self::Cloned,
            "design" => Self::Design,
            "preset" => Self::Preset,
            other => Self::Other(sanitize_text(other).0),
        }
    }

    /// Returns the pure-ASCII slug for this voice type.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Cloned => "cloned",
            Self::Design => "design",
            Self::Preset => "preset",
            Self::Other(val) => val.as_str(),
        }
    }

    fn to_source_kind(&self) -> VoiceSourceKind {
        match self {
            Self::Cloned | Self::Other(_) => VoiceSourceKind::WikiCloned,
            Self::Design => VoiceSourceKind::DesignedFallback,
            Self::Preset => VoiceSourceKind::LicensedPreset,
        }
    }
}

/// Parsed speaker entry from `cast_manifest.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrCastEntry {
    /// Spoiler-scrubbed, pure-ASCII map key under `cast:`.
    pub key: String,
    /// Spoiler-scrubbed, pure-ASCII `id` field (defaults to `key` when omitted).
    pub id: String,
    /// Spoiler-scrubbed, pure-ASCII display name.
    pub canonical_name: String,
    /// Parsed `voice_type` value (`cloned`, `design`, `preset`, or `other`).
    pub voice_type: Option<HsrVoiceType>,
    /// Parsed `non_commercial_only` boolean flag.
    pub non_commercial_only: Option<bool>,
    /// Optional active voice UUID string (`null` becomes `None`).
    pub voice_id: Option<String>,
    /// Optional `fallback_voice_id` UUID string.
    pub fallback_voice_id: Option<String>,
    /// Optional spoiler-scrubbed, pure-ASCII `fallback_voice_name`.
    pub fallback_voice_name: Option<String>,
    /// Optional spoiler-scrubbed, pure-ASCII OmniVoice `design_prompt`.
    pub design_prompt: Option<String>,
    /// Optional spoiler-scrubbed, pure-ASCII style summary.
    pub style: Option<String>,
    /// `true` when any field of this entry triggered runtime spoiler redaction.
    pub spoiler_scrubbed: bool,
}

/// Parsed subset of an `hsr_by_brando` `audio/cast_manifest.yaml` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrCastManifest {
    /// Optional `schema_version` scalar.
    pub schema_version: Option<String>,
    /// Optional `default_narrator_id` scalar (spoiler-scrubbed).
    pub default_narrator_id: Option<String>,
    /// Optional `default_fallback_voice_id` scalar.
    pub default_fallback_voice_id: Option<String>,
    /// Optional `default_fallback_voice_name` scalar (pure-ASCII, scrubbed).
    pub default_fallback_voice_name: Option<String>,
    /// Ordered cast entries parsed from `cast:`.
    pub entries: Vec<HsrCastEntry>,
}

/// Summary audit report for an `hsr_by_brando` `cast_manifest.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrManifestAuditReport {
    /// `true` when zero `AuditSeverity::Error` findings were emitted.
    pub ok: bool,
    /// Optional `schema_version` from manifest header.
    pub schema_version: Option<String>,
    /// Whether `default_fallback_voice_id` matches the locked commercial fallback UUID.
    pub default_fallback_matches_lock: bool,
    /// Total speaker entries parsed from `cast:`.
    pub total_entries: usize,
    /// Entries with `non_commercial_only: true`.
    pub non_commercial_only_count: usize,
    /// Entries with `non_commercial_only: false`.
    pub commercial_eligible_flag_count: usize,
    /// Entries omitting `non_commercial_only`.
    pub missing_non_commercial_flag_count: usize,
    /// Entries with `voice_type: cloned`.
    pub cloned_count: usize,
    /// Entries with `voice_type: design`.
    pub design_count: usize,
    /// Entries with `voice_type: preset`.
    pub preset_count: usize,
    /// Entries with an unrecognized or missing `voice_type`.
    pub unknown_voice_type_count: usize,
    /// Entries with `voice_type: design` that are also flagged `non_commercial_only: true`.
    pub design_marked_non_commercial_count: usize,
    /// Entries with `voice_type: preset` that are also flagged `non_commercial_only: true`.
    pub preset_marked_non_commercial_count: usize,
    /// Cloned speakers missing `non_commercial_only: true`.
    pub unflagged_cloned_speakers: Vec<String>,
    /// Speakers missing or mismatching the locked Commercial fallback UUID.
    pub missing_fallback_uuid_speakers: Vec<String>,
    /// Speakers missing a non-empty OmniVoice `design_prompt`.
    pub missing_design_prompt_speakers: Vec<String>,
    /// Count of entries where runtime spoiler firewall redaction was applied.
    pub spoiler_scrubbed_entries: usize,
    /// Pure-ASCII, spoiler-free diagnostic findings.
    pub findings: Vec<AuditFinding>,
}

/// Clean-room Commercial onboarding stub for a newly hydrated speaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialOnboardingStub {
    /// Canonical snake_case speaker ID.
    pub speaker_id: String,
    /// Pure-ASCII display name.
    pub display_name: String,
    /// Source wiki franchise.
    pub franchise: WikiFranchise,
    /// Baseline manifest `voice_type` (`"cloned"` for wiki-derived references).
    pub voice_type: String,
    /// Mandatory `true` for wiki-cloned voices.
    pub non_commercial_only: bool,
    /// Locked Commercial narrator fallback UUID.
    pub commercial_fallback_uuid: String,
    /// Pure-ASCII label for the locked Commercial narrator fallback voice.
    pub commercial_fallback_name: String,
    /// Pure-ASCII original OmniVoice `design_prompt` for clean-room synthesis.
    pub design_prompt: String,
    /// Pure-ASCII onboarding notes (no spoiler strings).
    pub notes: String,
}

fn is_invisible_format_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

/// Returns `true` when `input` contains the restricted spoiler token
/// (case-insensitive ASCII match, ignoring zero-width and BiDi format characters).
#[must_use]
pub fn contains_spoiler_token(input: &str) -> bool {
    let needle_len = FORBIDDEN_SPOILER_BYTES.len();
    let stripped: Vec<u8> = input
        .chars()
        .filter(|ch| !is_invisible_format_char(*ch))
        .flat_map(|ch| {
            let mut buf = [0_u8; 4];
            ch.encode_utf8(&mut buf).to_owned().into_bytes()
        })
        .map(|b| b.to_ascii_lowercase())
        .collect();
    if stripped.len() < needle_len {
        return false;
    }
    stripped
        .windows(needle_len)
        .any(|window| window == FORBIDDEN_SPOILER_BYTES)
}

/// Replaces any case-insensitive occurrence of the restricted spoiler token
/// with `[REDACTED]` and escapes non-ASCII characters deterministically.
///
/// Returns `(sanitized_ascii_text, was_scrubbed)`.
#[must_use]
pub fn sanitize_text(input: &str) -> (String, bool) {
    let mut scrubbed = false;
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let needle_len = FORBIDDEN_SPOILER_BYTES.len();
    let mut idx = 0usize;

    while idx < bytes.len() {
        if idx + needle_len <= bytes.len()
            && bytes[idx..idx + needle_len]
                .iter()
                .zip(FORBIDDEN_SPOILER_BYTES.iter())
                .all(|(actual, expected)| actual.to_ascii_lowercase() == *expected)
        {
            out.push_str(SPOILER_REDACTED_MARKER);
            scrubbed = true;
            idx += needle_len;
            continue;
        }
        let ch = input[idx..].chars().next().unwrap_or('\0');
        let ch_len = ch.len_utf8();
        if ch.is_ascii() {
            out.push(ch);
        } else {
            out.push_str(&to_ascii_display(&input[idx..idx + ch_len]));
        }
        idx += ch_len;
    }

    if !scrubbed && contains_spoiler_token(input) {
        return (SPOILER_REDACTED_MARKER.to_owned(), true);
    }

    (out, scrubbed)
}

fn leading_spaces(line: &str) -> usize {
    line.bytes().take_while(|b| *b == b' ').count()
}

fn strip_inline_comment(value: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let bytes = value.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            match b {
                b'\\' => escaped = true,
                b'"' => in_double = false,
                _ => {}
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'#' if idx == 0 || bytes[idx - 1].is_ascii_whitespace() => {
                return value[..idx].trim_end();
            }
            _ => {}
        }
    }
    value.trim_end()
}

fn unquote_scalar(raw: &str) -> Option<String> {
    let trimmed = strip_inline_comment(raw).trim();
    if trimmed.is_empty() || trimmed == "null" || trimmed == "~" {
        return None;
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        return Some(inner.replace("''", "'"));
    }
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        return Some(out);
    }
    Some(trimmed.to_owned())
}

fn parse_yaml_bool(
    line_no: usize,
    field: &str,
    raw: &str,
) -> Result<Option<bool>, HsrManifestParseError> {
    let Some(val) = unquote_scalar(raw) else {
        return Ok(None);
    };
    match val.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(Some(true)),
        "false" => Ok(Some(false)),
        other => Err(HsrManifestParseError::InvalidBoolean {
            line: line_no,
            field: field.to_owned(),
            value: sanitize_text(other).0,
        }),
    }
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            match b {
                b'\\' => escaped = true,
                b'"' => in_double = false,
                _ => {}
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b':' if idx + 1 == bytes.len() || bytes[idx + 1].is_ascii_whitespace() => {
                let key = line[..idx].trim();
                let value = line[idx + 1..].trim();
                return Some((key, value));
            }
            _ => {}
        }
    }
    None
}

fn is_block_scalar_indicator(val: &str) -> bool {
    matches!(val, "|" | ">" | "|-" | ">-" | "|+" | ">+")
}

#[derive(Default)]
struct EntryBuilder {
    key: String,
    id: Option<String>,
    canonical_name: Option<String>,
    voice_type: Option<HsrVoiceType>,
    non_commercial_only: Option<bool>,
    voice_id: Option<String>,
    fallback_voice_id: Option<String>,
    fallback_voice_name: Option<String>,
    design_prompt: Option<String>,
    style: Option<String>,
    spoiler_scrubbed: bool,
}

impl EntryBuilder {
    fn new(raw_key: &str) -> Self {
        let (key, scrubbed) = sanitize_text(raw_key);
        Self {
            key,
            spoiler_scrubbed: scrubbed,
            ..Self::default()
        }
    }

    fn record_scalar(&mut self, field: &str, raw_value: &str) {
        let (clean, scrubbed) = sanitize_text(raw_value);
        if scrubbed {
            self.spoiler_scrubbed = true;
        }
        match field {
            "id" => self.id = Some(clean),
            "canonical_name" => self.canonical_name = Some(clean),
            "voice_type" => self.voice_type = Some(HsrVoiceType::parse(&clean)),
            "voice_id" => self.voice_id = Some(clean),
            "fallback_voice_id" => self.fallback_voice_id = Some(clean),
            "fallback_voice_name" => self.fallback_voice_name = Some(clean),
            "design_prompt" => self.design_prompt = Some(clean),
            "style" => self.style = Some(clean),
            _ => {
                // Other fields (aliases, frame_narrator_persona, frame_narrator_ref, etc.)
                // are not stored, but spoiler hits still increment spoiler_scrubbed.
            }
        }
    }

    fn append_continuation(&mut self, field: &str, line: &str) {
        let (clean, scrubbed) = sanitize_text(line.trim());
        if scrubbed {
            self.spoiler_scrubbed = true;
        }
        if clean.is_empty() {
            return;
        }
        let target = match field {
            "design_prompt" => Some(&mut self.design_prompt),
            "style" => Some(&mut self.style),
            "canonical_name" => Some(&mut self.canonical_name),
            "fallback_voice_name" => Some(&mut self.fallback_voice_name),
            _ => None,
        };
        if let Some(slot) = target {
            match slot {
                Some(existing) if !existing.is_empty() => {
                    existing.push(' ');
                    existing.push_str(&clean);
                }
                _ => *slot = Some(clean),
            }
        }
    }

    fn finish(self) -> HsrCastEntry {
        let id = self.id.unwrap_or_else(|| self.key.clone());
        let canonical_name = self.canonical_name.unwrap_or_else(|| id.clone());
        HsrCastEntry {
            key: self.key,
            id,
            canonical_name,
            voice_type: self.voice_type,
            non_commercial_only: self.non_commercial_only,
            voice_id: self.voice_id,
            fallback_voice_id: self.fallback_voice_id,
            fallback_voice_name: self.fallback_voice_name,
            design_prompt: self.design_prompt,
            style: self.style,
            spoiler_scrubbed: self.spoiler_scrubbed,
        }
    }
}

/// Parses the subset of YAML used by `hsr_by_brando/audio/cast_manifest.yaml`.
///
/// Supports top-level scalar metadata, the `cast:` mapping, 2-space speaker keys,
/// 4-space fields, wrapped plain scalar continuations (6+ spaces), block scalars
/// (`|`, `>`, `|-`, `>-`, `|+`, `>+`), quoted strings, comments, `null`/`~`,
/// and sequence items. Spoiler tokens are scrubbed at runtime before leaving
/// the parser.
pub fn parse_hsr_cast_manifest_yaml(yaml: &str) -> Result<HsrCastManifest, HsrManifestParseError> {
    let mut schema_version = None;
    let mut default_narrator_id = None;
    let mut default_fallback_voice_id = None;
    let mut default_fallback_voice_name = None;
    let mut saw_cast = false;
    let mut in_cast = false;

    let mut entries = Vec::new();
    let mut current_entry: Option<EntryBuilder> = None;
    let mut active_field: Option<String> = None;
    let mut active_field_indent = 0usize;
    let mut active_block_scalar = false;

    for (idx, raw_line) in yaml.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = leading_spaces(line);

        if in_cast && indent > 0 {
            if let Some(ref field) = active_field
                && indent > active_field_indent
            {
                let content = if active_block_scalar {
                    trimmed
                } else {
                    strip_inline_comment(trimmed)
                };
                if let Some(entry) = current_entry.as_mut() {
                    if field == "aliases" && content.starts_with("- ") {
                        if contains_spoiler_token(content) {
                            entry.spoiler_scrubbed = true;
                        }
                    } else {
                        entry.append_continuation(field, content);
                    }
                }
                continue;
            }
            if active_field.as_deref() == Some("aliases")
                && indent == active_field_indent
                && trimmed.starts_with("- ")
            {
                if let Some(entry) = current_entry.as_mut()
                    && contains_spoiler_token(trimmed)
                {
                    entry.spoiler_scrubbed = true;
                }
                continue;
            }
        }

        active_block_scalar = false;

        if indent == 0 {
            if let Some(entry) = current_entry.take() {
                entries.push(entry.finish());
            }
            active_field = None;
            let Some((key, raw_val)) = split_key_value(line) else {
                return Err(HsrManifestParseError::InvalidLine {
                    line: line_no,
                    message: "expected top-level 'key: value' mapping".to_owned(),
                });
            };
            if key == "cast" {
                saw_cast = true;
                in_cast = true;
                continue;
            }
            in_cast = false;
            if let Some(val) = unquote_scalar(raw_val) {
                let (clean, _) = sanitize_text(&val);
                match key {
                    "schema_version" => schema_version = Some(clean),
                    "default_narrator_id" => default_narrator_id = Some(clean),
                    "default_fallback_voice_id" => default_fallback_voice_id = Some(clean),
                    "default_fallback_voice_name" => default_fallback_voice_name = Some(clean),
                    _ => {}
                }
            }
            continue;
        }

        if !in_cast {
            continue;
        }

        if indent == 2 {
            if let Some(entry) = current_entry.take() {
                entries.push(entry.finish());
            }
            active_field = None;
            let Some((key, raw_val)) = split_key_value(trimmed) else {
                return Err(HsrManifestParseError::InvalidLine {
                    line: line_no,
                    message: "expected 2-space speaker key mapping under 'cast:'".to_owned(),
                });
            };
            if !strip_inline_comment(raw_val).trim().is_empty() {
                return Err(HsrManifestParseError::InvalidLine {
                    line: line_no,
                    message: "expected nested mapping under speaker key".to_owned(),
                });
            }
            current_entry = Some(EntryBuilder::new(key));
            continue;
        }

        if indent == 4 {
            let Some(entry) = current_entry.as_mut() else {
                return Err(HsrManifestParseError::InvalidLine {
                    line: line_no,
                    message: "speaker field encountered before any speaker key".to_owned(),
                });
            };
            if trimmed.starts_with("- ") {
                if contains_spoiler_token(trimmed) {
                    entry.spoiler_scrubbed = true;
                }
                continue;
            }
            let Some((field, raw_val)) = split_key_value(trimmed) else {
                return Err(HsrManifestParseError::InvalidLine {
                    line: line_no,
                    message: "expected 'field: value' entry inside speaker mapping".to_owned(),
                });
            };
            let clean_val_token = strip_inline_comment(raw_val).trim();
            active_field = Some(field.to_owned());
            active_field_indent = indent;

            if is_block_scalar_indicator(clean_val_token) {
                active_block_scalar = true;
                continue;
            }

            if field == "non_commercial_only" {
                entry.non_commercial_only = parse_yaml_bool(line_no, field, raw_val)?;
                continue;
            }

            if let Some(val) = unquote_scalar(raw_val) {
                entry.record_scalar(field, &val);
            }
            continue;
        }

        return Err(HsrManifestParseError::InvalidLine {
            line: line_no,
            message: format!("unexpected indentation level {indent} under 'cast:'"),
        });
    }

    if let Some(entry) = current_entry.take() {
        entries.push(entry.finish());
    }

    if !saw_cast {
        return Err(HsrManifestParseError::MissingCastSection);
    }

    Ok(HsrCastManifest {
        schema_version,
        default_narrator_id,
        default_fallback_voice_id,
        default_fallback_voice_name,
        entries,
    })
}

/// Audits a parsed [`HsrCastManifest`] for licensing flags, voice types,
/// locked Commercial fallback UUID coverage, OmniVoice `design_prompt`
/// completeness, and runtime spoiler-firewall redactions.
#[must_use]
pub fn audit_hsr_cast_manifest(manifest: &HsrCastManifest) -> HsrManifestAuditReport {
    let mut findings = Vec::new();
    let mut non_commercial_only_count = 0usize;
    let mut commercial_eligible_flag_count = 0usize;
    let mut missing_non_commercial_flag_count = 0usize;
    let mut cloned_count = 0usize;
    let mut design_count = 0usize;
    let mut preset_count = 0usize;
    let mut unknown_voice_type_count = 0usize;
    let mut design_marked_non_commercial_count = 0usize;
    let mut preset_marked_non_commercial_count = 0usize;
    let mut unflagged_cloned_speakers = Vec::new();
    let mut missing_fallback_uuid_speakers = Vec::new();
    let mut missing_design_prompt_speakers = Vec::new();
    let mut spoiler_scrubbed_entries = 0usize;

    let default_fallback_matches_lock = manifest
        .default_fallback_voice_id
        .as_deref()
        .is_some_and(|uuid| uuid == COMMERCIAL_FALLBACK_NARRATOR_UUID);

    if let Some(ref header_uuid) = manifest.default_fallback_voice_id
        && header_uuid != COMMERCIAL_FALLBACK_NARRATOR_UUID
    {
        findings.push(AuditFinding {
            severity: AuditSeverity::Error,
            code: "invalid_default_fallback_uuid".to_owned(),
            speaker_id: None,
            message: format!(
                "default_fallback_voice_id '{}' does not match locked UUID {}",
                sanitize_text(header_uuid).0,
                COMMERCIAL_FALLBACK_NARRATOR_UUID
            ),
        });
    }

    for entry in &manifest.entries {
        if entry.spoiler_scrubbed {
            spoiler_scrubbed_entries = spoiler_scrubbed_entries.saturating_add(1);
        }

        match entry.non_commercial_only {
            Some(true) => non_commercial_only_count = non_commercial_only_count.saturating_add(1),
            Some(false) => {
                commercial_eligible_flag_count = commercial_eligible_flag_count.saturating_add(1);
            }
            None => {
                missing_non_commercial_flag_count =
                    missing_non_commercial_flag_count.saturating_add(1);
                findings.push(AuditFinding {
                    severity: AuditSeverity::Error,
                    code: "missing_non_commercial_flag".to_owned(),
                    speaker_id: Some(entry.key.clone()),
                    message: format!(
                        "speaker '{}' is missing non_commercial_only flag",
                        entry.key
                    ),
                });
            }
        }

        match entry.voice_type.as_ref() {
            Some(HsrVoiceType::Cloned) => {
                cloned_count += 1;
                if entry.non_commercial_only != Some(true) {
                    unflagged_cloned_speakers.push(entry.key.clone());
                    findings.push(AuditFinding {
                        severity: AuditSeverity::Error,
                        code: "cloned_missing_non_commercial_flag".to_owned(),
                        speaker_id: Some(entry.key.clone()),
                        message: format!(
                            "cloned speaker '{}' must set non_commercial_only: true",
                            entry.key
                        ),
                    });
                }
            }
            Some(HsrVoiceType::Design) => {
                design_count += 1;
                if entry.non_commercial_only == Some(true) {
                    design_marked_non_commercial_count += 1;
                }
            }
            Some(HsrVoiceType::Preset) => {
                preset_count += 1;
                if entry.non_commercial_only == Some(true) {
                    preset_marked_non_commercial_count += 1;
                }
            }
            Some(HsrVoiceType::Other(raw)) => {
                unknown_voice_type_count += 1;
                findings.push(AuditFinding {
                    severity: AuditSeverity::Warning,
                    code: "unknown_voice_type".to_owned(),
                    speaker_id: Some(entry.key.clone()),
                    message: format!(
                        "speaker '{}' has unrecognized voice_type '{raw}'",
                        entry.key
                    ),
                });
            }
            None => {
                unknown_voice_type_count += 1;
                findings.push(AuditFinding {
                    severity: AuditSeverity::Warning,
                    code: "missing_voice_type".to_owned(),
                    speaker_id: Some(entry.key.clone()),
                    message: format!("speaker '{}' is missing voice_type", entry.key),
                });
            }
        }

        let fallback_ok = entry
            .fallback_voice_id
            .as_deref()
            .is_some_and(|uuid| uuid == COMMERCIAL_FALLBACK_NARRATOR_UUID);
        if !fallback_ok {
            missing_fallback_uuid_speakers.push(entry.key.clone());
            let actual = entry.fallback_voice_id.as_deref().unwrap_or("<missing>");
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "invalid_commercial_fallback_uuid".to_owned(),
                speaker_id: Some(entry.key.clone()),
                message: format!(
                    "speaker '{}' fallback_voice_id '{}' does not match locked UUID {}",
                    entry.key,
                    sanitize_text(actual).0,
                    COMMERCIAL_FALLBACK_NARRATOR_UUID
                ),
            });
        }

        let has_prompt = entry
            .design_prompt
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty());
        if !has_prompt {
            missing_design_prompt_speakers.push(entry.key.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "missing_design_prompt".to_owned(),
                speaker_id: Some(entry.key.clone()),
                message: format!(
                    "speaker '{}' is missing a non-empty design_prompt",
                    entry.key
                ),
            });
        }
    }

    if design_marked_non_commercial_count > 0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "design_voice_marked_non_commercial".to_owned(),
            speaker_id: None,
            message: format!(
                "{design_marked_non_commercial_count} voice_type=design entries carry non_commercial_only=true; review for Commercial promotion"
            ),
        });
    }

    if preset_marked_non_commercial_count > 0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "preset_voice_marked_non_commercial".to_owned(),
            speaker_id: None,
            message: format!(
                "{preset_marked_non_commercial_count} voice_type=preset entries carry non_commercial_only=true; review licensing"
            ),
        });
    }

    if spoiler_scrubbed_entries > 0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "spoiler_firewall_redacted".to_owned(),
            speaker_id: None,
            message: format!(
                "runtime spoiler firewall scrubbed {spoiler_scrubbed_entries} manifest entries"
            ),
        });
    }

    let ok = !findings
        .iter()
        .any(|finding| finding.severity == AuditSeverity::Error);

    HsrManifestAuditReport {
        ok,
        schema_version: manifest.schema_version.clone(),
        default_fallback_matches_lock,
        total_entries: manifest.entries.len(),
        non_commercial_only_count,
        commercial_eligible_flag_count,
        missing_non_commercial_flag_count,
        cloned_count,
        design_count,
        preset_count,
        unknown_voice_type_count,
        design_marked_non_commercial_count,
        preset_marked_non_commercial_count,
        unflagged_cloned_speakers,
        missing_fallback_uuid_speakers,
        missing_design_prompt_speakers,
        spoiler_scrubbed_entries,
        findings,
    }
}

/// Parses and audits raw `cast_manifest.yaml` text in one step.
pub fn audit_hsr_cast_manifest_yaml(
    yaml: &str,
) -> Result<HsrManifestAuditReport, HsrManifestParseError> {
    let manifest = parse_hsr_cast_manifest_yaml(yaml)?;
    Ok(audit_hsr_cast_manifest(&manifest))
}

/// Converts a parsed [`HsrCastManifest`] into the crate's generic
/// [`VoiceCatalogManifest`] for cross-profile audits via `audit_catalog`.
#[must_use]
pub fn to_voice_catalog_manifest(manifest: &HsrCastManifest) -> VoiceCatalogManifest {
    let entries = manifest
        .entries
        .iter()
        .map(|entry| {
            let source_kind = entry
                .voice_type
                .as_ref()
                .map_or(VoiceSourceKind::WikiCloned, HsrVoiceType::to_source_kind);
            VoiceCastEntry {
                speaker_id: entry.id.clone(),
                display_name: entry.canonical_name.clone(),
                franchise: WikiFranchise::HonkaiStarRail,
                source_kind,
                non_commercial_only: entry.non_commercial_only.unwrap_or(false),
                voice_id: entry.voice_id.clone(),
                design_prompt: entry.design_prompt.clone().unwrap_or_default(),
                commercial_fallback_uuid: entry.fallback_voice_id.clone().unwrap_or_default(),
                clips: Vec::new(),
            }
        })
        .collect();
    VoiceCatalogManifest {
        schema_version: 1,
        entries,
    }
}

/// Generates clean-room Commercial onboarding stubs for the 7 newly hydrated
/// Honkai: Star Rail speakers.
///
/// Each stub sets `non_commercial_only: true` for its wiki-cloned baseline,
/// binds the locked Commercial narrator fallback UUID
/// (`00613a3b-6460-4b4c-81df-13b06418310e`), and supplies an original pure-ASCII
/// OmniVoice `design_prompt`.
#[must_use]
pub fn generate_hydrated_onboarding_stubs() -> Vec<CommercialOnboardingStub> {
    let specs: [(&str, &str, &str, &str); 7] = [
        (
            "aventurine_waveflair",
            "Aventurine Waveflair",
            "Smooth confident young man with light baritone-tenor polish, buoyant wry phrasing, relaxed coastal warmth, and crisp playful timing that steadies under pressure.",
            "Alternate variant onboarding stub; base 'aventurine' already exists in cast_manifest.yaml.",
        ),
        (
            "fugue",
            "Fugue",
            "Graceful adult woman with poised warm alto-mezzo timbre, measured unhurried diction, faint wistful stillness beneath courteous poise, and clean resonant phrasing.",
            "New standalone speaker onboarding stub; wiki-cloned reference remains non-commercial only.",
        ),
        (
            "luka",
            "Luka",
            "Energetic young man with bright sturdy tenor-baritone voice, earnest punchy rhythm, candid streetwise warmth, and steady determination during quieter lines.",
            "New standalone speaker onboarding stub; wiki-cloned reference remains non-commercial only.",
        ),
        (
            "lukacs",
            "Lukacs",
            "Grounded adult man with firm clear baritone register, disciplined economical cadence, dry practical honesty, and calm protective weight without theatrical boom.",
            "New standalone speaker onboarding stub; wiki-cloned reference remains non-commercial only.",
        ),
        (
            "lynx",
            "Lynx",
            "Quiet young woman with soft clear mezzo register, calm observant pacing, dry understated humor, and steady matter-of-fact composure suited to field notes.",
            "New standalone speaker onboarding stub; wiki-cloned reference remains non-commercial only.",
        ),
        (
            "robin_summeretto",
            "Robin Summeretto",
            "Bright lyrical young woman with airy soprano-mezzo warmth, gentle buoyant cadence, clear polished articulation, and sunlit optimism that stays grounded in dialogue.",
            "Alternate variant onboarding stub; base 'robin' already exists in cast_manifest.yaml.",
        ),
        (
            "the_herta",
            "The Herta",
            "Commanding adult woman with crystalline cool alto-mezzo tone, brisk razor-precise articulation, unbothered aristocratic poise, and wry amused impatience.",
            "Distinct full-form onboarding stub; base 'herta' already exists in cast_manifest.yaml.",
        ),
    ];

    specs
        .into_iter()
        .map(
            |(speaker_id, display_name, design_prompt, notes)| CommercialOnboardingStub {
                speaker_id: speaker_id.to_owned(),
                display_name: display_name.to_owned(),
                franchise: WikiFranchise::HonkaiStarRail,
                voice_type: "cloned".to_owned(),
                non_commercial_only: true,
                commercial_fallback_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
                commercial_fallback_name: COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME.to_owned(),
                design_prompt: design_prompt.to_owned(),
                notes: notes.to_owned(),
            },
        )
        .collect()
}

/// Converts a [`CommercialOnboardingStub`] into a [`VoiceCastEntry`] compatible
/// with `audit_catalog` and `resolve_voice_with_commercial_fallback`.
#[must_use]
pub fn onboarding_stub_to_voice_entry(stub: &CommercialOnboardingStub) -> VoiceCastEntry {
    VoiceCastEntry {
        speaker_id: stub.speaker_id.clone(),
        display_name: stub.display_name.clone(),
        franchise: stub.franchise,
        source_kind: VoiceSourceKind::WikiCloned,
        non_commercial_only: stub.non_commercial_only,
        voice_id: None,
        design_prompt: stub.design_prompt.clone(),
        commercial_fallback_uuid: stub.commercial_fallback_uuid.clone(),
        clips: Vec::new(),
    }
}

/// Renders onboarding stubs as pure-ASCII `cast_manifest.yaml` entries that
/// round-trip cleanly through [`parse_hsr_cast_manifest_yaml`] and pass
/// [`audit_hsr_cast_manifest`].
#[must_use]
pub fn render_onboarding_stubs_yaml(stubs: &[CommercialOnboardingStub]) -> String {
    let mut out = String::new();
    out.push_str("schema_version: '1.0'\n");
    out.push_str(&format!(
        "default_fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n"
    ));
    out.push_str(&format!(
        "default_fallback_voice_name: {COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME}\n"
    ));
    out.push_str("cast:\n");
    for stub in stubs {
        out.push_str(&format!("  {}:\n", stub.speaker_id));
        out.push_str(&format!("    id: {}\n", stub.speaker_id));
        out.push_str(&format!("    canonical_name: {}\n", stub.display_name));
        out.push_str("    voice_id: null\n");
        out.push_str(&format!("    voice_type: {}\n", stub.voice_type));
        out.push_str(&format!(
            "    non_commercial_only: {}\n",
            stub.non_commercial_only
        ));
        out.push_str(&format!("    design_prompt: {}\n", stub.design_prompt));
        out.push_str(&format!(
            "    fallback_voice_id: {}\n",
            stub.commercial_fallback_uuid
        ));
        out.push_str(&format!(
            "    fallback_voice_name: {}\n",
            stub.commercial_fallback_name
        ));
    }
    out
}

/// Returns the canonical display names of onboarding stubs that are not yet
/// present in `manifest` (matched case-insensitively on `key`, `id`, or
/// `canonical_name`).
#[must_use]
pub fn find_missing_onboarding_speakers(
    manifest: &HsrCastManifest,
    stubs: &[CommercialOnboardingStub],
) -> Vec<String> {
    let mut present: BTreeSet<String> = BTreeSet::new();
    for entry in &manifest.entries {
        present.insert(entry.key.to_ascii_lowercase());
        present.insert(entry.id.to_ascii_lowercase());
        present.insert(entry.canonical_name.to_ascii_lowercase());
    }
    stubs
        .iter()
        .filter(|stub| {
            !present.contains(&stub.speaker_id.to_ascii_lowercase())
                && !present.contains(&stub.display_name.to_ascii_lowercase())
        })
        .map(|stub| stub.display_name.clone())
        .collect()
}

/// Formats an [`HsrManifestAuditReport`] as deterministic pure-ASCII text.
#[must_use]
pub fn format_hsr_manifest_audit_text(report: &HsrManifestAuditReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "HSR cast_manifest audit (ok={}, total={}, non_commercial_only={}, commercial_flag_false={}, cloned={}, design={}, preset={}, unknown={})\n",
        report.ok,
        report.total_entries,
        report.non_commercial_only_count,
        report.commercial_eligible_flag_count,
        report.cloned_count,
        report.design_count,
        report.preset_count,
        report.unknown_voice_type_count
    ));
    out.push_str(&format!(
        "Readiness gates: default_fallback_ok={}, unflagged_cloned={}, missing_fallback_uuid={}, missing_design_prompt={}, design_marked_non_commercial={}, preset_marked_non_commercial={}, spoiler_scrubbed={}\n",
        report.default_fallback_matches_lock,
        report.unflagged_cloned_speakers.len(),
        report.missing_fallback_uuid_speakers.len(),
        report.missing_design_prompt_speakers.len(),
        report.design_marked_non_commercial_count,
        report.preset_marked_non_commercial_count,
        report.spoiler_scrubbed_entries
    ));
    if !report.findings.is_empty() {
        out.push_str("Findings:\n");
        for finding in &report.findings {
            let sev = match finding.severity {
                AuditSeverity::Error => "ERROR",
                AuditSeverity::Warning => "WARN",
            };
            out.push_str(&format!(
                "- [{sev}] {}: {}\n",
                sanitize_text(&finding.code).0,
                sanitize_text(&finding.message).0
            ));
        }
    }
    out
}
