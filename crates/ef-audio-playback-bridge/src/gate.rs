//! Fail-closed `DistributionProfile::Commercial` voice licensing gate combining
//! `ef-audio-director` audits with `ef-voice-cast-bridge` cue resolution.

use ef_audio_director::{
    AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID, CommercialAudioGateReport,
    DistributionProfile, audit_commercial_audio_gate,
};
use ef_voice_cast_bridge::{
    DEFAULT_FALLBACK_NARRATOR_ID, OfflineVoiceManifest, ResolvedVoiceCue,
    resolve_voice_cue_for_profile,
};

use crate::error::AudioPlaybackError;
use crate::manifest::CastManifestEntry;

/// Result of enforcing the licensing gate across a speaker roster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceGateOutcome {
    /// Aggregate commercial/non-commercial audit report from `ef-audio-director`.
    pub audit_report: CommercialAudioGateReport,
    /// Per-speaker resolved cues produced by `ef-voice-cast-bridge`.
    pub resolutions: Vec<ResolvedVoiceCue>,
    /// Number of cloned voices substituted with the canonical narrator fallback.
    pub fallback_count: usize,
}

/// Evaluates a list of cast manifest entries against `profile`.
///
/// Under [`DistributionProfile::Commercial`], every cloned voice (`non_commercial_only: true`
/// or `voice_type: "cloned"`) MUST carry a non-empty OmniVoice `design_prompt` and the
/// canonical narrator fallback ID (`00613a3b-6460-4b4c-81df-13b06418310e`). Any missing
/// fallback fails closed with [`AudioPlaybackError::CommercialGateBlocked`].
///
/// Cloned `voice_id` values and local `.voicebox.zip` asset paths are NEVER leaked in
/// `Commercial` resolutions.
pub fn enforce_voice_gate(
    cast_entries: &[CastManifestEntry],
    profile: DistributionProfile,
) -> Result<VoiceGateOutcome, AudioPlaybackError> {
    let licenses: Vec<AudioAssetLicense> = cast_entries
        .iter()
        .map(CastManifestEntry::to_audio_asset_license)
        .collect();
    let audit_report = audit_commercial_audio_gate(&licenses, profile);

    if !audit_report.passed {
        return Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count: audit_report.blocked_assets.len(),
            blocked_ids: audit_report.blocked_assets.join(", "),
        });
    }

    let mut manifest = OfflineVoiceManifest::new();
    for entry in cast_entries {
        manifest.insert(entry.to_voice_profile_ref());
    }

    let mut resolutions = Vec::with_capacity(cast_entries.len());
    for entry in cast_entries {
        let resolved = resolve_voice_cue_for_profile(&manifest, &entry.id, profile)?;
        if profile == DistributionProfile::Commercial && entry.is_cloned_voice() {
            let leaks_cloned_id = resolved.resolved_profile_id == entry.voice_id
                && entry.voice_id != CANONICAL_NARRATOR_FALLBACK_ID;
            let leaks_asset = resolved.offline_asset_path.is_some();
            let valid_fallback = resolved.resolved_profile_id == DEFAULT_FALLBACK_NARRATOR_ID
                && resolved.fallback_applied
                && resolved
                    .omnivoice_design_prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty());

            if leaks_cloned_id || leaks_asset || !valid_fallback {
                return Err(AudioPlaybackError::CommercialGateBlocked {
                    blocked_count: 1,
                    blocked_ids: entry.id.clone(),
                });
            }
        }
        resolutions.push(resolved);
    }

    let fallback_count = resolutions.iter().filter(|r| r.fallback_applied).count();
    Ok(VoiceGateOutcome {
        audit_report,
        resolutions,
        fallback_count,
    })
}
