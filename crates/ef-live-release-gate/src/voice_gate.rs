//! Fail-closed Commercial vs NonCommercial voice licensing gate.
//!
//! Enforces that **zero** cloned wiki `.ogg` / `non_commercial_only` voices are
//! shipped inside `Commercial` release bundles, and that every cast member
//! preserves a valid OmniVoice `design_prompt` and canonical narrator fallback.

use serde::{Deserialize, Serialize};

/// Canonical speaker key of the frame narrator.
pub const CANONICAL_NARRATOR_SPEAKER_ID: &str = "narrator";

/// Locked canonical display name of the frame narrator.
pub const CANONICAL_NARRATOR_NAME: &str = "Aha \u{00B7} Calibre narrator";

/// Locked canonical UUID of `Aha \u{00B7} Calibre narrator`.
pub const CANONICAL_NARRATOR_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Target distribution profile governing cloned voice eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceDistributionMode {
    /// Strict commercial build: zero cloned `.ogg` voices allowed in bundle.
    Commercial,
    /// Non-commercial build: cloned `.ogg` voices allowed with attribution.
    NonCommercial,
}

/// Origin classification for a cast voice profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSourceKind {
    /// Commercially cleared preset narrator/character voice.
    Preset,
    /// Commercially cleared voice synthesized from an OmniVoice design prompt.
    OmniVoiceDesign,
    /// Voice cloned from wiki reference `.ogg` audio (`non_commercial_only`).
    ClonedWikiOgg,
}

impl VoiceSourceKind {
    /// Returns `true` iff this voice source originates from non-commercial cloned `.ogg` audio.
    #[must_use]
    pub const fn is_cloned_ogg(self) -> bool {
        matches!(self, Self::ClonedWikiOgg)
    }
}

/// Single cast voice entry audited by [`evaluate_voice_licensing_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceAssetRecord {
    /// Canonical speaker key (e.g. `"narrator"`, `"stelle"`).
    pub speaker_id: String,
    /// Display name for diagnostics.
    pub display_name: String,
    /// Synthesis origin classification.
    pub source_kind: VoiceSourceKind,
    /// Whether this voice asset is restricted to non-commercial distributions.
    pub non_commercial_only: bool,
    /// Whether the raw voice asset itself is packaged in the release bundle.
    pub shipped_in_bundle: bool,
    /// Required OmniVoice design prompt for commercial fallback rendering.
    pub omnivoice_design_prompt: Option<String>,
    /// Required fallback voice UUID (`CANONICAL_NARRATOR_FALLBACK_UUID`).
    pub fallback_voice_id: Option<String>,
}

impl VoiceAssetRecord {
    /// Returns `true` if this asset is cloned `.ogg` or tagged `non_commercial_only`.
    #[must_use]
    pub const fn is_restricted_non_commercial(&self) -> bool {
        self.non_commercial_only || self.source_kind.is_cloned_ogg()
    }
}

/// Finding emitted by the voice licensing gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFindingKind {
    /// A cloned `.ogg` or `non_commercial_only` voice was included in a Commercial bundle.
    CommercialVoiceLeak,
    /// Missing OmniVoice `design_prompt` or invalid narrator fallback UUID.
    VoiceFallbackInvalid,
    /// Canonical narrator entry missing, misconfigured, or marked non-commercial.
    NarratorLockBroken,
}

/// Single deterministic voice licensing violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceFinding {
    /// Typed violation category.
    pub kind: VoiceFindingKind,
    /// Speaker identifier triggering the finding.
    pub speaker_id: String,
    /// Human-readable diagnostic.
    pub detail: String,
}

/// Summary report emitted by [`evaluate_voice_licensing_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLicensingGateReport {
    /// Distribution profile enforced.
    pub mode: VoiceDistributionMode,
    /// Total cast voice records audited.
    pub total_cast_entries: usize,
    /// Total commercially cleared native/preset/design voices.
    pub commercial_cleared_count: usize,
    /// Total restricted cloned `.ogg` voices excluded/substituted under `Commercial`.
    pub cloned_excluded_count: usize,
    /// Total restricted cloned `.ogg` voices shipped in the bundle (`0` required in `Commercial`).
    pub cloned_shipped_in_bundle_count: usize,
    /// Total restricted cloned `.ogg` voices permitted with attribution (`NonCommercial` only).
    pub attribution_required_count: usize,
    /// Whether the canonical `Aha \u{00B7} Calibre narrator` lock held.
    pub narrator_lock_ok: bool,
    /// `true` iff zero violations were detected.
    pub passed: bool,
    /// Deterministic ordered violations.
    pub findings: Vec<VoiceFinding>,
}

/// Returns the canonical release baseline cast manifest (commercial-clean).
#[must_use]
pub fn canonical_voice_cast_baseline() -> Vec<VoiceAssetRecord> {
    vec![
        VoiceAssetRecord {
            speaker_id: CANONICAL_NARRATOR_SPEAKER_ID.to_owned(),
            display_name: CANONICAL_NARRATOR_NAME.to_owned(),
            source_kind: VoiceSourceKind::Preset,
            non_commercial_only: false,
            shipped_in_bundle: true,
            omnivoice_design_prompt: Some(
                "wry cosmic storyteller, calm baritone, crisp theatrical diction".to_owned(),
            ),
            fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
        },
        VoiceAssetRecord {
            speaker_id: "stelle".to_owned(),
            display_name: "Stelle".to_owned(),
            source_kind: VoiceSourceKind::OmniVoiceDesign,
            non_commercial_only: false,
            shipped_in_bundle: true,
            omnivoice_design_prompt: Some(
                "grounded deadpan young woman, cool alto, dry understated timing".to_owned(),
            ),
            fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
        },
        VoiceAssetRecord {
            speaker_id: "dan_heng".to_owned(),
            display_name: "Dan Heng".to_owned(),
            source_kind: VoiceSourceKind::ClonedWikiOgg,
            non_commercial_only: true,
            shipped_in_bundle: false,
            omnivoice_design_prompt: Some(
                "measured archivist baritone, restrained scholarly cadence".to_owned(),
            ),
            fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
        },
        VoiceAssetRecord {
            speaker_id: "march_7th".to_owned(),
            display_name: "March 7th".to_owned(),
            source_kind: VoiceSourceKind::ClonedWikiOgg,
            non_commercial_only: true,
            shipped_in_bundle: false,
            omnivoice_design_prompt: Some(
                "bright expressive mezzo-soprano, brisk optimistic phrasing".to_owned(),
            ),
            fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
        },
    ]
}

/// Evaluates voice licensing and narrator fallback invariants fail-closed.
#[must_use]
pub fn evaluate_voice_licensing_gate(
    mode: VoiceDistributionMode,
    cast: &[VoiceAssetRecord],
) -> VoiceLicensingGateReport {
    let mut findings = Vec::new();
    let mut commercial_cleared_count = 0usize;
    let mut cloned_excluded_count = 0usize;
    let mut cloned_shipped_in_bundle_count = 0usize;
    let mut attribution_required_count = 0usize;

    let mut narrator_lock_ok = false;
    let narrators: Vec<&VoiceAssetRecord> = cast
        .iter()
        .filter(|entry| entry.speaker_id == CANONICAL_NARRATOR_SPEAKER_ID)
        .collect();
    match narrators.as_slice() {
        [] => findings.push(VoiceFinding {
            kind: VoiceFindingKind::NarratorLockBroken,
            speaker_id: CANONICAL_NARRATOR_SPEAKER_ID.to_owned(),
            detail: "missing canonical `narrator` entry".to_owned(),
        }),
        [narrator] => {
            let fallback_ok =
                narrator.fallback_voice_id.as_deref() == Some(CANONICAL_NARRATOR_FALLBACK_UUID);
            let prompt_ok = narrator
                .omnivoice_design_prompt
                .as_deref()
                .is_some_and(|p| {
                    !ef_core::spoiler_norm::strip_control_and_invisible(p)
                        .trim()
                        .is_empty()
                });
            if !fallback_ok {
                findings.push(VoiceFinding {
                    kind: VoiceFindingKind::NarratorLockBroken,
                    speaker_id: narrator.speaker_id.clone(),
                    detail: format!(
                        "canonical narrator fallback_voice_id must equal {CANONICAL_NARRATOR_FALLBACK_UUID}"
                    ),
                });
            } else if narrator.is_restricted_non_commercial() {
                findings.push(VoiceFinding {
                    kind: VoiceFindingKind::NarratorLockBroken,
                    speaker_id: narrator.speaker_id.clone(),
                    detail: "canonical narrator must not be cloned or non_commercial_only"
                        .to_owned(),
                });
            } else if !prompt_ok {
                findings.push(VoiceFinding {
                    kind: VoiceFindingKind::NarratorLockBroken,
                    speaker_id: narrator.speaker_id.clone(),
                    detail: "canonical narrator missing OmniVoice design_prompt".to_owned(),
                });
            } else {
                narrator_lock_ok = true;
            }
        }
        _ => findings.push(VoiceFinding {
            kind: VoiceFindingKind::NarratorLockBroken,
            speaker_id: CANONICAL_NARRATOR_SPEAKER_ID.to_owned(),
            detail: "duplicate canonical `narrator` entries are forbidden".to_owned(),
        }),
    }

    for entry in cast {
        let is_restricted = entry.is_restricted_non_commercial();
        if !is_restricted {
            commercial_cleared_count += 1;
            continue;
        }

        let has_prompt = entry.omnivoice_design_prompt.as_deref().is_some_and(|p| {
            !ef_core::spoiler_norm::strip_control_and_invisible(p)
                .trim()
                .is_empty()
        });
        let has_valid_fallback =
            entry.fallback_voice_id.as_deref() == Some(CANONICAL_NARRATOR_FALLBACK_UUID);

        if !has_prompt {
            findings.push(VoiceFinding {
                kind: VoiceFindingKind::VoiceFallbackInvalid,
                speaker_id: entry.speaker_id.clone(),
                detail: "restricted cloned voice missing OmniVoice design_prompt".to_owned(),
            });
        }
        if !has_valid_fallback {
            findings.push(VoiceFinding {
                kind: VoiceFindingKind::VoiceFallbackInvalid,
                speaker_id: entry.speaker_id.clone(),
                detail: format!(
                    "restricted cloned voice fallback_voice_id must equal {CANONICAL_NARRATOR_FALLBACK_UUID}"
                ),
            });
        }

        if entry.shipped_in_bundle {
            cloned_shipped_in_bundle_count += 1;
            match mode {
                VoiceDistributionMode::Commercial => findings.push(VoiceFinding {
                    kind: VoiceFindingKind::CommercialVoiceLeak,
                    speaker_id: entry.speaker_id.clone(),
                    detail: format!(
                        "cloned/non-commercial voice `{}` ({}) is forbidden in Commercial release bundles",
                        entry.display_name, entry.speaker_id
                    ),
                }),
                VoiceDistributionMode::NonCommercial => {
                    attribution_required_count += 1;
                }
            }
        } else {
            cloned_excluded_count += 1;
        }
    }

    findings.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.speaker_id.cmp(&b.speaker_id))
            .then_with(|| a.detail.cmp(&b.detail))
    });

    VoiceLicensingGateReport {
        mode,
        total_cast_entries: cast.len(),
        commercial_cleared_count,
        cloned_excluded_count,
        cloned_shipped_in_bundle_count,
        attribution_required_count,
        narrator_lock_ok,
        passed: findings.is_empty(),
        findings,
    }
}
