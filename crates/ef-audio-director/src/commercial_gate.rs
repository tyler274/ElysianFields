//! Fail-closed commercial voice and audio licensing gate.

use ef_asset_baker::VoiceboxLineCue;
pub use ef_asset_pipeline::DistributionProfile;
use serde::{Deserialize, Serialize};

/// Canonical commercially cleared narrator fallback voice identifier.
pub const CANONICAL_NARRATOR_FALLBACK_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Origin classification for a voiced audio asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSourceKind {
    /// Cloned from wiki reference `.ogg` audio (non-commercial only).
    WikiClonedVoice,
    /// Synthesized from a clean OmniVoice design prompt.
    OmniVoiceDesignPrompt,
    /// Canonical narrator fallback voice.
    NarratorFallbackAha,
}

/// Licensing metadata audited before shipping an audio asset under a distribution profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioAssetLicense {
    /// Unique asset or cue identifier.
    pub asset_id: String,
    /// Source voice synthesis method.
    pub source_kind: VoiceSourceKind,
    /// `true` when the asset is restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Required OmniVoice design prompt for commercial fallback resolution.
    pub fallback_design_prompt: Option<String>,
    /// Required narrator fallback ID (`CANONICAL_NARRATOR_FALLBACK_ID`) for commercial resolution.
    pub narrator_fallback_id: Option<String>,
}

/// Outcome assigned to an individual audio asset by [`audit_commercial_audio_gate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetGateDisposition {
    /// Cleared directly with no restrictions or substitution.
    Allowed,
    /// Allowed in non-commercial builds with required attribution notice.
    AllowedWithAttribution,
    /// Cloned/non-commercial asset resolved safely to commercial fallback.
    SubstitutedWithFallback,
    /// Rejected fail-closed under the active distribution profile.
    Blocked,
}

/// Per-asset audit record emitted by [`audit_commercial_audio_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetGateDecision {
    /// Audited asset identifier.
    pub asset_id: String,
    /// Source classification of the asset.
    pub source_kind: VoiceSourceKind,
    /// Enforcement outcome for this asset.
    pub disposition: AssetGateDisposition,
    /// Active voice ID selected after gating (`None` if blocked).
    pub resolved_voice_id: Option<String>,
    /// Human-readable audit note.
    pub note: String,
}

/// Aggregate result returned by [`audit_commercial_audio_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialAudioGateReport {
    /// Distribution profile enforced during the audit.
    pub profile: DistributionProfile,
    /// `true` when zero assets were blocked.
    pub passed: bool,
    /// Total assets audited.
    pub total_assets: usize,
    /// Count of assets allowed directly (`Allowed` or `AllowedWithAttribution`).
    pub allowed_count: usize,
    /// Count of commercial assets substituted via OmniVoice design prompt + narrator fallback.
    pub substituted_count: usize,
    /// Count of non-commercial assets requiring attribution.
    pub attribution_required_count: usize,
    /// Asset IDs blocked by fail-closed enforcement.
    pub blocked_assets: Vec<String>,
    /// Ordered per-asset audit decisions.
    pub decisions: Vec<AssetGateDecision>,
}

/// Audits a batch of [`AudioAssetLicense`] records against `profile`.
///
/// Under [`DistributionProfile::Commercial`], any asset marked `non_commercial_only`
/// or synthesized from [`VoiceSourceKind::WikiClonedVoice`] is **blocked** unless it
/// carries both a non-empty `fallback_design_prompt` and `narrator_fallback_id` equal
/// to [`CANONICAL_NARRATOR_FALLBACK_ID`].
///
/// Under [`DistributionProfile::NonCommercial`], cloned voices are allowed with an
/// explicit attribution audit note.
#[must_use]
pub fn audit_commercial_audio_gate(
    assets: &[AudioAssetLicense],
    profile: DistributionProfile,
) -> CommercialAudioGateReport {
    let mut allowed_count = 0_usize;
    let mut substituted_count = 0_usize;
    let mut attribution_required_count = 0_usize;
    let mut blocked_assets = Vec::new();
    let mut decisions = Vec::with_capacity(assets.len());

    for asset in assets {
        let trimmed_id = asset.asset_id.trim();
        if trimmed_id.is_empty() {
            blocked_assets.push(String::new());
            decisions.push(AssetGateDecision {
                asset_id: asset.asset_id.clone(),
                source_kind: asset.source_kind,
                disposition: AssetGateDisposition::Blocked,
                resolved_voice_id: None,
                note: "asset_id must not be empty".to_owned(),
            });
            continue;
        }

        let requires_nc_guard =
            asset.non_commercial_only || asset.source_kind == VoiceSourceKind::WikiClonedVoice;

        match profile {
            DistributionProfile::Commercial => {
                if requires_nc_guard {
                    let has_design_prompt = asset
                        .fallback_design_prompt
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|prompt| !prompt.is_empty());
                    let has_narrator_fallback = asset
                        .narrator_fallback_id
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|id| id == CANONICAL_NARRATOR_FALLBACK_ID);

                    if has_design_prompt && has_narrator_fallback {
                        substituted_count += 1;
                        decisions.push(AssetGateDecision {
                            asset_id: asset.asset_id.clone(),
                            source_kind: asset.source_kind,
                            disposition: AssetGateDisposition::SubstitutedWithFallback,
                            resolved_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
                            note: "non-commercial cloned voice resolved to OmniVoice design prompt with canonical narrator fallback".to_owned(),
                        });
                    } else {
                        let missing = match (has_design_prompt, has_narrator_fallback) {
                            (false, false) => {
                                "missing fallback_design_prompt and canonical narrator_fallback_id"
                            }
                            (false, true) => "missing non-empty fallback_design_prompt",
                            (true, false) => "missing or non-canonical narrator_fallback_id",
                            (true, true) => unreachable!(),
                        };
                        blocked_assets.push(asset.asset_id.clone());
                        decisions.push(AssetGateDecision {
                            asset_id: asset.asset_id.clone(),
                            source_kind: asset.source_kind,
                            disposition: AssetGateDisposition::Blocked,
                            resolved_voice_id: None,
                            note: format!(
                                "blocked under Commercial profile: {missing} (expected narrator fallback {CANONICAL_NARRATOR_FALLBACK_ID})"
                            ),
                        });
                    }
                } else {
                    let resolved = match asset.source_kind {
                        VoiceSourceKind::NarratorFallbackAha => {
                            CANONICAL_NARRATOR_FALLBACK_ID.to_owned()
                        }
                        VoiceSourceKind::OmniVoiceDesignPrompt
                        | VoiceSourceKind::WikiClonedVoice => asset.asset_id.clone(),
                    };
                    allowed_count += 1;
                    decisions.push(AssetGateDecision {
                        asset_id: asset.asset_id.clone(),
                        source_kind: asset.source_kind,
                        disposition: AssetGateDisposition::Allowed,
                        resolved_voice_id: Some(resolved),
                        note: "cleared for Commercial distribution".to_owned(),
                    });
                }
            }
            DistributionProfile::NonCommercial => {
                if requires_nc_guard {
                    allowed_count += 1;
                    attribution_required_count += 1;
                    decisions.push(AssetGateDecision {
                        asset_id: asset.asset_id.clone(),
                        source_kind: asset.source_kind,
                        disposition: AssetGateDisposition::AllowedWithAttribution,
                        resolved_voice_id: Some(asset.asset_id.clone()),
                        note: "allowed under NonCommercial profile with attribution required for wiki-cloned voice".to_owned(),
                    });
                } else {
                    allowed_count += 1;
                    let resolved = match asset.source_kind {
                        VoiceSourceKind::NarratorFallbackAha => {
                            CANONICAL_NARRATOR_FALLBACK_ID.to_owned()
                        }
                        VoiceSourceKind::OmniVoiceDesignPrompt
                        | VoiceSourceKind::WikiClonedVoice => asset.asset_id.clone(),
                    };
                    decisions.push(AssetGateDecision {
                        asset_id: asset.asset_id.clone(),
                        source_kind: asset.source_kind,
                        disposition: AssetGateDisposition::Allowed,
                        resolved_voice_id: Some(resolved),
                        note: "allowed under NonCommercial profile".to_owned(),
                    });
                }
            }
        }
    }

    CommercialAudioGateReport {
        profile,
        passed: blocked_assets.is_empty(),
        total_assets: assets.len(),
        allowed_count,
        substituted_count,
        attribution_required_count,
        blocked_assets,
        decisions,
    }
}

/// Converts baked [`VoiceboxLineCue`] entries into [`AudioAssetLicense`] records
/// suitable for auditing via [`audit_commercial_audio_gate`].
#[must_use]
pub fn voicebox_cues_to_licenses(
    cues: &[VoiceboxLineCue],
    default_design_prompt: Option<&str>,
    default_narrator_fallback_id: Option<&str>,
) -> Vec<AudioAssetLicense> {
    cues.iter()
        .map(|cue| {
            let source_kind = if cue.cloned_voice {
                VoiceSourceKind::WikiClonedVoice
            } else if cue.fallback_voice_id.as_deref() == Some(CANONICAL_NARRATOR_FALLBACK_ID) {
                VoiceSourceKind::NarratorFallbackAha
            } else {
                VoiceSourceKind::OmniVoiceDesignPrompt
            };
            let narrator_fallback_id = cue
                .fallback_voice_id
                .clone()
                .or_else(|| default_narrator_fallback_id.map(str::to_owned));
            let fallback_design_prompt = if cue.cloned_voice {
                default_design_prompt.map(str::to_owned)
            } else {
                None
            };
            AudioAssetLicense {
                asset_id: cue.cue_filename.clone(),
                source_kind,
                non_commercial_only: cue.cloned_voice,
                fallback_design_prompt,
                narrator_fallback_id,
            }
        })
        .collect()
}
