//! Fail-closed `DistributionProfile::{Commercial, NonCommercial}` voice licensing gate
//! and canonical narrator UUID lock enforcement.

pub use ef_audio_director::DistributionProfile;
use ef_audio_director::{
    AssetGateDisposition, AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID,
    CommercialAudioGateReport, audit_commercial_audio_gate,
};
use ef_audio_playback_bridge::{CastManifestEntry, enforce_voice_gate};
use ef_voice_cast_bridge::{DEFAULT_FALLBACK_NARRATOR_ID, ResolvedVoiceCue};
use serde::{Deserialize, Serialize};

use crate::error::AudiobookExportError;

/// Locked canonical display name of the frame narrator.
pub const CANONICAL_NARRATOR_NAME: &str = "Aha \u{00b7} Calibre narrator";

/// Locked canonical UUID of `Aha - Calibre narrator`.
pub const CANONICAL_NARRATOR_UUID: &str = CANONICAL_NARRATOR_FALLBACK_ID;

/// Canonical speaker key of the frame narrator.
pub const CANONICAL_NARRATOR_SPEAKER_ID: &str = "narrator";

/// Per-speaker licensing decision emitted during snapshot export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensedCastDecision {
    /// Canonical speaker key (e.g. `"narrator"`, `"stelle"`).
    pub speaker_id: String,
    /// Human-readable speaker display name.
    pub display_name: String,
    /// Original voice classification (`"preset"`, `"cloned"`, `"design"`).
    pub original_voice_type: String,
    /// Whether the source voice is restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Disposition assigned by `ef-audio-director`.
    pub disposition: AssetGateDisposition,
    /// Active voice profile UUID selected after licensing enforcement.
    pub resolved_voice_id: String,
    /// `true` if a non-commercial cloned voice fell back to `Aha - Calibre narrator`.
    pub fallback_applied: bool,
    /// Active OmniVoice design prompt used when fallback or prompt guidance applies.
    pub omnivoice_design_prompt: Option<String>,
    /// Offline `.voicebox.zip` path (always `None` for cloned voices under `Commercial`).
    pub offline_asset_path: Option<String>,
    /// Human-readable audit note.
    pub note: String,
}

/// Complete licensing audit result produced by [`enforce_cast_licensing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLicensingAudit {
    /// Active distribution profile enforced.
    pub profile: DistributionProfile,
    /// `true` when zero assets were blocked and the narrator lock held.
    pub passed: bool,
    /// Total cast members evaluated.
    pub total_voices: usize,
    /// Number of commercially cleared native/preset voices.
    pub native_count: usize,
    /// Number of source voices marked `non_commercial_only` or `"cloned"`.
    pub cloned_count: usize,
    /// Number of cloned voices replaced by OmniVoice `design_prompt` + narrator fallback.
    pub fallback_substituted_count: usize,
    /// Number of non-commercial voices cleared with attribution under `NonCommercial`.
    pub attribution_required_count: usize,
    /// Underlying `ef-audio-director` gate report.
    pub audit_report: CommercialAudioGateReport,
    /// Underlying `ef-voice-cast-bridge` resolved voice cues.
    pub resolutions: Vec<ResolvedVoiceCue>,
    /// Ordered per-speaker licensing decisions.
    pub decisions: Vec<LicensedCastDecision>,
}

/// Verifies the locked canonical frame narrator invariants on a cast slice.
///
/// Enforces:
/// 1. `CANONICAL_NARRATOR_UUID == DEFAULT_FALLBACK_NARRATOR_ID`.
/// 2. A `"narrator"` entry exists.
/// 3. Its `voice_id` and `fallback_voice_id` both equal [`CANONICAL_NARRATOR_UUID`].
/// 4. It is never marked `non_commercial_only` or `"cloned"`.
pub fn validate_narrator_lock(
    cast: &[CastManifestEntry],
) -> Result<&CastManifestEntry, AudiobookExportError> {
    if CANONICAL_NARRATOR_UUID != DEFAULT_FALLBACK_NARRATOR_ID {
        return Err(AudiobookExportError::InvalidNarratorUuid {
            expected: CANONICAL_NARRATOR_UUID,
            actual: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        });
    }

    let mut narrator: Option<&CastManifestEntry> = None;
    for entry in cast {
        if entry.id == CANONICAL_NARRATOR_SPEAKER_ID {
            if narrator.is_some() {
                return Err(AudiobookExportError::InvalidManifest {
                    reason:
                        "duplicate canonical frame narrator entry (`narrator`) in cast manifest"
                            .to_owned(),
                });
            }
            narrator = Some(entry);
        }
    }
    let narrator = narrator.ok_or(AudiobookExportError::MissingNarratorEntry)?;

    if narrator.voice_id != CANONICAL_NARRATOR_UUID {
        return Err(AudiobookExportError::InvalidNarratorUuid {
            expected: CANONICAL_NARRATOR_UUID,
            actual: narrator.voice_id.clone(),
        });
    }
    if narrator.fallback_voice_id != CANONICAL_NARRATOR_UUID {
        return Err(AudiobookExportError::InvalidFallbackNarrator {
            speaker_id: narrator.id.clone(),
            expected: CANONICAL_NARRATOR_UUID,
            actual: narrator.fallback_voice_id.clone(),
        });
    }
    if narrator.is_cloned_voice() {
        return Err(AudiobookExportError::NarratorMarkedNonCommercial {
            speaker_id: narrator.id.clone(),
        });
    }

    Ok(narrator)
}

/// Enforces the locked narrator invariants and strict `DistributionProfile` voice gate.
///
/// Under [`DistributionProfile::Commercial`]:
/// - Every `non_commercial_only` / wiki `.ogg`-cloned voice **fails closed** unless it
///   carries both a non-empty OmniVoice `design_prompt` and `fallback_voice_id` equal to
///   [`CANONICAL_NARRATOR_UUID`] (`00613a3b-6460-4b4c-81df-13b06418310e`).
/// - Resolved output NEVER leaks cloned `voice_id` values or local `.voicebox.zip` paths.
///
/// Under [`DistributionProfile::NonCommercial`]:
/// - Wiki `.ogg`-cloned voices are permitted with `AllowedWithAttribution` disposition and
///   retain their local offline voice profile references.
pub fn enforce_cast_licensing(
    cast: &[CastManifestEntry],
    profile: DistributionProfile,
) -> Result<VoiceLicensingAudit, AudiobookExportError> {
    validate_narrator_lock(cast)?;

    // Fail closed with specific diagnostics before invoking the bridge gate.
    if profile == DistributionProfile::Commercial {
        for entry in cast {
            if entry.is_cloned_voice() {
                if entry.design_prompt.trim().is_empty() {
                    return Err(AudiobookExportError::MissingDesignPrompt {
                        speaker_id: entry.id.clone(),
                    });
                }
                if entry.fallback_voice_id.trim() != CANONICAL_NARRATOR_UUID {
                    return Err(AudiobookExportError::InvalidFallbackNarrator {
                        speaker_id: entry.id.clone(),
                        expected: CANONICAL_NARRATOR_UUID,
                        actual: entry.fallback_voice_id.clone(),
                    });
                }
            }
        }
    }

    let gate_outcome = enforce_voice_gate(cast, profile).map_err(|err| match err {
        ef_audio_playback_bridge::AudioPlaybackError::CommercialGateBlocked {
            blocked_count,
            blocked_ids,
        } => AudiobookExportError::CommercialGateBlocked {
            blocked_count,
            blocked_ids,
        },
        other => AudiobookExportError::PlaybackBridge(other),
    })?;

    let mut native_count = 0_usize;
    let mut cloned_count = 0_usize;
    let mut decisions = Vec::with_capacity(cast.len());

    for ((entry, resolved), gate_decision) in cast
        .iter()
        .zip(gate_outcome.resolutions.iter())
        .zip(gate_outcome.audit_report.decisions.iter())
    {
        if entry.is_cloned_voice() {
            cloned_count += 1;
        } else {
            native_count += 1;
        }

        // Extra defense-in-depth: never expose cloned ID or offline asset under Commercial.
        if profile == DistributionProfile::Commercial && entry.is_cloned_voice() {
            let leaks_cloned_id = resolved.resolved_profile_id == entry.voice_id
                && entry.voice_id != CANONICAL_NARRATOR_UUID;
            let leaks_asset = resolved.offline_asset_path.is_some();
            if leaks_cloned_id
                || leaks_asset
                || !resolved.fallback_applied
                || resolved.resolved_profile_id != CANONICAL_NARRATOR_UUID
            {
                return Err(AudiobookExportError::CommercialGateBlocked {
                    blocked_count: 1,
                    blocked_ids: entry.id.clone(),
                });
            }
        }

        decisions.push(LicensedCastDecision {
            speaker_id: entry.id.clone(),
            display_name: entry.canonical_name.clone(),
            original_voice_type: entry.voice_type.clone(),
            non_commercial_only: entry.is_cloned_voice(),
            disposition: gate_decision.disposition,
            resolved_voice_id: resolved.resolved_profile_id.clone(),
            fallback_applied: resolved.fallback_applied,
            omnivoice_design_prompt: resolved.omnivoice_design_prompt.clone(),
            offline_asset_path: resolved.offline_asset_path.clone(),
            note: gate_decision.note.clone(),
        });
    }

    Ok(VoiceLicensingAudit {
        profile,
        passed: gate_outcome.audit_report.passed,
        total_voices: cast.len(),
        native_count,
        cloned_count,
        fallback_substituted_count: gate_outcome.fallback_count,
        attribution_required_count: gate_outcome.audit_report.attribution_required_count,
        audit_report: gate_outcome.audit_report,
        resolutions: gate_outcome.resolutions,
        decisions,
    })
}

/// Non-failing inspection helper forwarding cast licenses directly to `ef-audio-director`.
#[must_use]
pub fn inspect_cast_licenses(
    cast: &[CastManifestEntry],
    profile: DistributionProfile,
) -> CommercialAudioGateReport {
    let licenses: Vec<AudioAssetLicense> = cast
        .iter()
        .map(CastManifestEntry::to_audio_asset_license)
        .collect();
    audit_commercial_audio_gate(&licenses, profile)
}
