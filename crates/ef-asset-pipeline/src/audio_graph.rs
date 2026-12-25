//! Audio stem validation, loop integrity, boss-phase transition graph, and
//! fail-closed commercial voice licensing checks.

use std::collections::{BTreeMap, BTreeSet};

pub use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

/// Semantic category for an audio stem inside a soundtrack or dialogue graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemKind {
    MusicLoop,
    BossPhaseTransition,
    SfxOneShot,
    VoiceLine,
    AmbienceBed,
}

/// Specification of a single audio stem asset with loudness and licensing metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioStemSpec {
    /// Unique stem identifier.
    pub id: String,
    /// Role of this stem inside the audio graph.
    pub kind: StemKind,
    /// Sample rate in Hertz (must be positive).
    pub sample_rate_hz: u32,
    /// Channel count (must be positive).
    pub channels: u8,
    /// Total frame count of the stem (must be positive).
    pub frame_count: u64,
    /// Optional inclusive loop start frame.
    pub loop_start_frame: Option<u64>,
    /// Optional exclusive loop end frame.
    pub loop_end_frame: Option<u64>,
    /// Integrated target loudness in LUFS.
    pub target_lufs: f32,
    /// Measured maximum true peak in dBTP.
    pub peak_dbtp: f32,
    /// `true` if synthesized from a cloned reference voice.
    pub cloned_voice: bool,
    /// Optional replacement stem ID providing a non-cloned fallback voice.
    pub fallback_voice_id: Option<String>,
    /// License classification tag (e.g. `"commercial-cleared"`, `"non-commercial-only"`).
    pub license_tag: String,
}

/// Directed transition edge linking two boss-phase music/stinger stems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseTransitionEdge {
    /// Source stem identifier.
    pub from_stem_id: String,
    /// Destination stem identifier.
    pub to_stem_id: String,
    /// Boss phase index activated by this transition.
    pub phase_index: u32,
    /// Crossfade duration in milliseconds.
    pub crossfade_ms: u32,
    /// Optional one-shot stinger stem identifier overlaid during the transition.
    #[serde(default)]
    pub stinger_stem_id: Option<String>,
}

/// Machine-readable diagnostic category for audio graph validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioIssueCode {
    EmptyStemId,
    DuplicateStemId,
    InvalidSampleRate,
    InvalidChannels,
    InvalidFrameCount,
    IncompleteLoopRange,
    InvalidLoopRange,
    MissingRequiredLoop,
    InvalidLoudness,
    InsufficientHeadroom,
    EmptyLicenseTag,
    CommercialLicenseBlocked,
    EdgeUnknownStem,
    EdgeSelfLoop,
    DuplicateTransitionEdge,
}

/// Individual finding reported by [`validate_audio_graph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioValidationIssue {
    /// Structured diagnostic code.
    pub code: AudioIssueCode,
    /// Stem or edge identifier associated with the issue.
    pub subject_id: String,
    /// Human-readable description of the violation.
    pub message: String,
}

/// Aggregate result of validating audio stems and boss-phase transition edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioValidationReport {
    /// Distribution profile enforced during validation.
    pub profile: DistributionProfile,
    /// `true` when zero issues were recorded.
    pub passed: bool,
    /// Total stems inspected.
    pub stem_count: usize,
    /// Total transition edges inspected.
    pub edge_count: usize,
    /// Stem IDs rejected by the fail-closed commercial licensing gate.
    pub blocked_commercial_stems: Vec<String>,
    /// Ordered list of validation findings.
    pub issues: Vec<AudioValidationIssue>,
}

const MIN_TARGET_LUFS: f32 = -60.0;
const MAX_TARGET_LUFS: f32 = -6.0;
const MAX_TRUE_PEAK_DBTP: f32 = -0.5;

/// Validates stem sample rates, loop ranges, loudness/true-peak headroom,
/// boss-phase transition edge references, and the fail-closed commercial licensing gate.
///
/// Under [`DistributionProfile::Commercial`], any stem with `cloned_voice == true`
/// is **rejected** unless `fallback_voice_id` resolves to an existing stem in `stems`
/// whose `cloned_voice` is `false` and whose `license_tag` is commercially cleared.
#[must_use]
pub fn validate_audio_graph(
    stems: &[AudioStemSpec],
    edges: &[BossPhaseTransitionEdge],
    profile: DistributionProfile,
) -> AudioValidationReport {
    let mut issues = Vec::new();
    let mut blocked_commercial_stems = Vec::new();
    let mut stem_map: BTreeMap<&str, &AudioStemSpec> = BTreeMap::new();

    for stem in stems {
        let id = stem.id.trim();
        if id.is_empty() {
            push_issue(
                &mut issues,
                AudioIssueCode::EmptyStemId,
                String::new(),
                "audio stem id must not be empty".to_owned(),
            );
            continue;
        }
        if stem_map.insert(id, stem).is_some() {
            push_issue(
                &mut issues,
                AudioIssueCode::DuplicateStemId,
                id.to_owned(),
                format!("duplicate audio stem id '{id}'"),
            );
        }
    }

    for stem in stems {
        validate_stem(
            stem,
            &stem_map,
            profile,
            &mut blocked_commercial_stems,
            &mut issues,
        );
    }

    validate_edges(edges, &stem_map, &mut issues);

    AudioValidationReport {
        profile,
        passed: issues.is_empty(),
        stem_count: stems.len(),
        edge_count: edges.len(),
        blocked_commercial_stems,
        issues,
    }
}

fn validate_stem(
    stem: &AudioStemSpec,
    stem_map: &BTreeMap<&str, &AudioStemSpec>,
    profile: DistributionProfile,
    blocked_commercial_stems: &mut Vec<String>,
    issues: &mut Vec<AudioValidationIssue>,
) {
    let id = stem.id.as_str();

    if stem.sample_rate_hz == 0 {
        push_issue(
            issues,
            AudioIssueCode::InvalidSampleRate,
            id.to_owned(),
            format!("stem '{id}' sample_rate_hz must be > 0"),
        );
    }
    if stem.channels == 0 {
        push_issue(
            issues,
            AudioIssueCode::InvalidChannels,
            id.to_owned(),
            format!("stem '{id}' channels must be > 0"),
        );
    }
    if stem.frame_count == 0 {
        push_issue(
            issues,
            AudioIssueCode::InvalidFrameCount,
            id.to_owned(),
            format!("stem '{id}' frame_count must be > 0"),
        );
    }

    match (stem.loop_start_frame, stem.loop_end_frame) {
        (Some(start), Some(end)) => {
            if start >= end || end > stem.frame_count {
                push_issue(
                    issues,
                    AudioIssueCode::InvalidLoopRange,
                    id.to_owned(),
                    format!(
                        "stem '{id}' loop range [{start}, {end}) invalid for frame_count {}",
                        stem.frame_count
                    ),
                );
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            push_issue(
                issues,
                AudioIssueCode::IncompleteLoopRange,
                id.to_owned(),
                format!("stem '{id}' must specify both loop_start_frame and loop_end_frame"),
            );
        }
        (None, None) => {
            if matches!(stem.kind, StemKind::MusicLoop | StemKind::AmbienceBed) {
                push_issue(
                    issues,
                    AudioIssueCode::MissingRequiredLoop,
                    id.to_owned(),
                    format!(
                        "looping stem '{id}' ({:?}) requires explicit loop bounds",
                        stem.kind
                    ),
                );
            }
        }
    }

    if !stem.target_lufs.is_finite()
        || !(MIN_TARGET_LUFS..=MAX_TARGET_LUFS).contains(&stem.target_lufs)
    {
        push_issue(
            issues,
            AudioIssueCode::InvalidLoudness,
            id.to_owned(),
            format!(
                "stem '{id}' target_lufs ({}) must be finite and within [{MIN_TARGET_LUFS}, {MAX_TARGET_LUFS}]",
                stem.target_lufs
            ),
        );
    }

    if !stem.peak_dbtp.is_finite() || stem.peak_dbtp > MAX_TRUE_PEAK_DBTP {
        push_issue(
            issues,
            AudioIssueCode::InsufficientHeadroom,
            id.to_owned(),
            format!(
                "stem '{id}' peak_dbtp ({}) exceeds headroom ceiling {MAX_TRUE_PEAK_DBTP} dBTP",
                stem.peak_dbtp
            ),
        );
    }

    if stem.license_tag.trim().is_empty() {
        push_issue(
            issues,
            AudioIssueCode::EmptyLicenseTag,
            id.to_owned(),
            format!("stem '{id}' license_tag must not be empty"),
        );
    }

    if profile == DistributionProfile::Commercial {
        validate_commercial_gate(stem, stem_map, blocked_commercial_stems, issues);
    }
}

fn validate_commercial_gate(
    stem: &AudioStemSpec,
    stem_map: &BTreeMap<&str, &AudioStemSpec>,
    blocked_commercial_stems: &mut Vec<String>,
    issues: &mut Vec<AudioValidationIssue>,
) {
    let id = stem.id.as_str();

    if stem.cloned_voice {
        let cleared_by_fallback = match stem.fallback_voice_id.as_deref().map(str::trim) {
            Some(fb_id) if !fb_id.is_empty() => match stem_map.get(fb_id) {
                Some(fallback) => {
                    !fallback.cloned_voice
                        && !fallback.license_tag.trim().is_empty()
                        && !is_non_commercial_tag(&fallback.license_tag)
                }
                None => false,
            },
            _ => false,
        };

        if !cleared_by_fallback {
            blocked_commercial_stems.push(id.to_owned());
            push_issue(
                issues,
                AudioIssueCode::CommercialLicenseBlocked,
                id.to_owned(),
                format!(
                    "cloned voice stem '{id}' blocked under Commercial profile: missing valid non-cloned fallback voice"
                ),
            );
        }
    } else if is_non_commercial_tag(&stem.license_tag) {
        blocked_commercial_stems.push(id.to_owned());
        push_issue(
            issues,
            AudioIssueCode::CommercialLicenseBlocked,
            id.to_owned(),
            format!(
                "stem '{id}' license_tag '{}' is non-commercial under Commercial profile",
                stem.license_tag
            ),
        );
    }
}

fn validate_edges(
    edges: &[BossPhaseTransitionEdge],
    stem_map: &BTreeMap<&str, &AudioStemSpec>,
    issues: &mut Vec<AudioValidationIssue>,
) {
    let mut seen_edges = BTreeSet::new();

    for edge in edges {
        let edge_label = format!(
            "{}->{}:p{}",
            edge.from_stem_id, edge.to_stem_id, edge.phase_index
        );

        if !seen_edges.insert((
            edge.from_stem_id.as_str(),
            edge.to_stem_id.as_str(),
            edge.phase_index,
        )) {
            push_issue(
                issues,
                AudioIssueCode::DuplicateTransitionEdge,
                edge_label.clone(),
                format!("duplicate boss-phase transition edge '{edge_label}'"),
            );
        }

        if edge.from_stem_id == edge.to_stem_id {
            push_issue(
                issues,
                AudioIssueCode::EdgeSelfLoop,
                edge_label.clone(),
                format!("boss-phase edge '{edge_label}' must connect distinct stems"),
            );
        }

        if !stem_map.contains_key(edge.from_stem_id.as_str()) {
            push_issue(
                issues,
                AudioIssueCode::EdgeUnknownStem,
                edge_label.clone(),
                format!(
                    "boss-phase edge '{edge_label}' references unknown from_stem_id '{}'",
                    edge.from_stem_id
                ),
            );
        }
        if !stem_map.contains_key(edge.to_stem_id.as_str()) {
            push_issue(
                issues,
                AudioIssueCode::EdgeUnknownStem,
                edge_label.clone(),
                format!(
                    "boss-phase edge '{edge_label}' references unknown to_stem_id '{}'",
                    edge.to_stem_id
                ),
            );
        }
        if let Some(stinger) = &edge.stinger_stem_id
            && !stem_map.contains_key(stinger.as_str())
        {
            push_issue(
                issues,
                AudioIssueCode::EdgeUnknownStem,
                edge_label.clone(),
                format!(
                    "boss-phase edge '{edge_label}' references unknown stinger_stem_id '{stinger}'"
                ),
            );
        }
    }
}

fn is_non_commercial_tag(tag: &str) -> bool {
    let lower = tag.trim().to_ascii_lowercase();
    lower.contains("non-commercial")
        || lower.contains("non_commercial")
        || lower.contains("noncommercial")
        || lower.contains("nc-only")
        || lower.contains("cc-by-nc")
}

fn push_issue(
    issues: &mut Vec<AudioValidationIssue>,
    code: AudioIssueCode,
    subject_id: String,
    message: String,
) {
    issues.push(AudioValidationIssue {
        code,
        subject_id,
        message,
    });
}
