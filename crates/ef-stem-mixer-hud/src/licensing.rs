//! Fail-closed commercial voice licensing gate for `.ogg`-cloned Voicebox stems.

use serde::{Deserialize, Serialize};

use crate::error::StemMixerError;
use crate::types::StemChannel;

/// Locked canonical fallback narrator display name.
pub const CANONICAL_NARRATOR_NAME: &str = "Aha | Calibre narrator";

/// Locked canonical fallback narrator UUID.
pub const CANONICAL_NARRATOR_FALLBACK_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Distribution profile governing commercial voice-licensing compliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DistributionProfile {
    /// Commercial release: blocks `.ogg`-cloned stems and routes to canonical narrator fallback.
    Commercial,
    /// Non-commercial release: permits `.ogg`-cloned stems with explicit attribution notice.
    NonCommercial,
}

impl DistributionProfile {
    /// Stable machine key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commercial => "commercial",
            Self::NonCommercial => "non_commercial",
        }
    }
}

/// Provenance class of a voice stem registered with the mixer HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceStemOrigin {
    /// Built-in or cleared studio preset voice safe for commercial builds.
    NativePreset,
    /// Synthesized prompt-designed voice safe for commercial builds.
    OmniVoiceDesign { design_prompt: String },
    /// Reference `.ogg`-cloned voice restricted to non-commercial builds.
    OggCloned { source_asset: String },
}

impl VoiceStemOrigin {
    /// Returns `true` when this voice origin is inherently non-commercial.
    #[must_use]
    pub const fn is_ogg_cloned(&self) -> bool {
        matches!(self, Self::OggCloned { .. })
    }

    /// Stable machine label.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::NativePreset => "native_preset",
            Self::OmniVoiceDesign { .. } => "omnivoice_design",
            Self::OggCloned { .. } => "ogg_cloned",
        }
    }
}

/// A voice stem bound to `Voice` or `Narrator` with licensing metadata and fallback target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStemBinding {
    pub stem_id: String,
    pub channel: StemChannel,
    pub display_name: String,
    pub voice_id: String,
    pub origin: VoiceStemOrigin,
    pub non_commercial_only: bool,
    pub fallback_voice_id: String,
    pub fallback_voice_name: String,
    pub fallback_design_prompt: Option<String>,
}

fn has_control_or_invisible(text: &str) -> bool {
    text.chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
}

impl VoiceStemBinding {
    /// Constructs a commercially cleared native preset stem with the canonical narrator fallback.
    #[must_use]
    pub fn native(
        stem_id: impl Into<String>,
        channel: StemChannel,
        display_name: impl Into<String>,
        voice_id: impl Into<String>,
    ) -> Self {
        Self {
            stem_id: stem_id.into(),
            channel,
            display_name: display_name.into(),
            voice_id: voice_id.into(),
            origin: VoiceStemOrigin::NativePreset,
            non_commercial_only: false,
            fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
            fallback_design_prompt: None,
        }
    }

    /// Constructs a non-commercial `.ogg`-cloned stem that automatically falls back to
    /// `Aha | Calibre narrator` (`00613a3b-6460-4b4c-81df-13b06418310e`) under `Commercial`.
    #[must_use]
    pub fn ogg_cloned(
        stem_id: impl Into<String>,
        channel: StemChannel,
        display_name: impl Into<String>,
        voice_id: impl Into<String>,
        source_asset: impl Into<String>,
        fallback_design_prompt: impl Into<String>,
    ) -> Self {
        Self {
            stem_id: stem_id.into(),
            channel,
            display_name: display_name.into(),
            voice_id: voice_id.into(),
            origin: VoiceStemOrigin::OggCloned {
                source_asset: source_asset.into(),
            },
            non_commercial_only: true,
            fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
            fallback_design_prompt: Some(fallback_design_prompt.into()),
        }
    }

    /// Returns `true` if this binding is restricted to non-commercial builds.
    ///
    /// `.ogg`-cloned origins are always treated as non-commercial regardless of the boolean flag.
    #[must_use]
    pub const fn requires_non_commercial(&self) -> bool {
        self.non_commercial_only || self.origin.is_ogg_cloned()
    }

    /// Validates structural invariants for the binding.
    pub fn validate(&self) -> Result<(), StemMixerError> {
        if self.stem_id.trim().is_empty() {
            return Err(StemMixerError::EmptyStemId);
        }
        if has_control_or_invisible(&self.stem_id)
            || has_control_or_invisible(&self.voice_id)
            || has_control_or_invisible(&self.display_name)
            || has_control_or_invisible(&self.fallback_voice_id)
        {
            return Err(StemMixerError::InvalidState {
                reason: "voice stem metadata must not contain control or invisible characters"
                    .to_owned(),
            });
        }
        if self.voice_id.trim().is_empty() {
            return Err(StemMixerError::EmptyVoiceId {
                stem_id: self.stem_id.clone(),
            });
        }
        if !self.channel.is_speech() {
            return Err(StemMixerError::InvalidVoiceChannel {
                stem_id: self.stem_id.clone(),
                channel: self.channel,
            });
        }
        Ok(())
    }
}

/// Resolution disposition for a voice stem under the active `DistributionProfile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StemLicenseDisposition {
    /// Commercially cleared; original voice profile remains active.
    Cleared,
    /// Non-commercial voice permitted under `NonCommercial` with required attribution.
    AllowedWithAttribution { notice: String },
    /// Non-commercial voice blocked under `Commercial` and rerouted to canonical fallback.
    FallbackSubstituted {
        fallback_voice_id: String,
        fallback_voice_name: String,
        reason: String,
    },
    /// Non-commercial voice blocked because its commercial fallback is missing or invalid.
    BlockedMissingFallback { reason: String },
}

/// Per-stem licensing compliance record displayed in the mixer HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemLicenseEntry {
    pub stem_id: String,
    pub channel: StemChannel,
    pub display_name: String,
    pub original_voice_id: String,
    pub resolved_voice_id: String,
    pub resolved_voice_name: String,
    pub flagged_non_commercial: bool,
    pub fallback_active: bool,
    pub disposition: StemLicenseDisposition,
}

/// Aggregate licensing compliance audit across all registered voice stems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensingComplianceReport {
    pub profile: DistributionProfile,
    pub compliant: bool,
    pub commercial_leak_count: usize,
    pub flagged_non_commercial_count: usize,
    pub fallback_substituted_count: usize,
    pub attribution_required_count: usize,
    pub cleared_count: usize,
    pub blocked_count: usize,
    pub entries: Vec<StemLicenseEntry>,
}

/// Evaluates all registered voice stems against `profile`, failing closed on commercial leaks.
#[must_use]
pub fn evaluate_licensing(
    profile: DistributionProfile,
    bindings: &[VoiceStemBinding],
) -> LicensingComplianceReport {
    let mut entries = Vec::with_capacity(bindings.len());
    let mut flagged_non_commercial_count = 0usize;
    let mut fallback_substituted_count = 0usize;
    let mut attribution_required_count = 0usize;
    let mut cleared_count = 0usize;
    let mut blocked_count = 0usize;
    let mut commercial_leak_count = 0usize;

    let mut sorted: Vec<&VoiceStemBinding> = bindings.iter().collect();
    sorted.sort_by(|a, b| a.stem_id.cmp(&b.stem_id));

    for binding in sorted {
        let non_commercial = binding.requires_non_commercial();
        if non_commercial {
            flagged_non_commercial_count = flagged_non_commercial_count.saturating_add(1);
        }

        let entry = match (profile, non_commercial) {
            (_, false) => {
                cleared_count = cleared_count.saturating_add(1);
                StemLicenseEntry {
                    stem_id: binding.stem_id.clone(),
                    channel: binding.channel,
                    display_name: binding.display_name.clone(),
                    original_voice_id: binding.voice_id.clone(),
                    resolved_voice_id: binding.voice_id.clone(),
                    resolved_voice_name: binding.display_name.clone(),
                    flagged_non_commercial: false,
                    fallback_active: false,
                    disposition: StemLicenseDisposition::Cleared,
                }
            }
            (DistributionProfile::NonCommercial, true) => {
                attribution_required_count = attribution_required_count.saturating_add(1);
                let source = match &binding.origin {
                    VoiceStemOrigin::OggCloned { source_asset } => source_asset.as_str(),
                    VoiceStemOrigin::NativePreset => "flagged_non_commercial",
                    VoiceStemOrigin::OmniVoiceDesign { .. } => "flagged_non_commercial",
                };
                StemLicenseEntry {
                    stem_id: binding.stem_id.clone(),
                    channel: binding.channel,
                    display_name: binding.display_name.clone(),
                    original_voice_id: binding.voice_id.clone(),
                    resolved_voice_id: binding.voice_id.clone(),
                    resolved_voice_name: binding.display_name.clone(),
                    flagged_non_commercial: true,
                    fallback_active: false,
                    disposition: StemLicenseDisposition::AllowedWithAttribution {
                        notice: format!("Non-commercial reference asset: {source}"),
                    },
                }
            }
            (DistributionProfile::Commercial, true) => {
                let valid_fallback = binding.fallback_voice_id == CANONICAL_NARRATOR_FALLBACK_ID;
                if valid_fallback {
                    fallback_substituted_count = fallback_substituted_count.saturating_add(1);
                    StemLicenseEntry {
                        stem_id: binding.stem_id.clone(),
                        channel: binding.channel,
                        display_name: binding.display_name.clone(),
                        original_voice_id: binding.voice_id.clone(),
                        resolved_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                        resolved_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
                        flagged_non_commercial: true,
                        fallback_active: true,
                        disposition: StemLicenseDisposition::FallbackSubstituted {
                            fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                            fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
                            reason:
                                "non-commercial .ogg-cloned stem substituted for commercial safety"
                                    .to_owned(),
                        },
                    }
                } else {
                    blocked_count = blocked_count.saturating_add(1);
                    commercial_leak_count = commercial_leak_count.saturating_add(1);
                    StemLicenseEntry {
                        stem_id: binding.stem_id.clone(),
                        channel: binding.channel,
                        display_name: binding.display_name.clone(),
                        original_voice_id: binding.voice_id.clone(),
                        resolved_voice_id: String::new(),
                        resolved_voice_name: String::new(),
                        flagged_non_commercial: true,
                        fallback_active: false,
                        disposition: StemLicenseDisposition::BlockedMissingFallback {
                            reason: format!(
                                "expected fallback '{CANONICAL_NARRATOR_FALLBACK_ID}', found '{}'",
                                binding.fallback_voice_id
                            ),
                        },
                    }
                }
            }
        };

        // Defense-in-depth check: never allow a non-commercial source UUID to survive under Commercial.
        if profile == DistributionProfile::Commercial
            && non_commercial
            && entry.resolved_voice_id == binding.voice_id
            && entry.resolved_voice_id != CANONICAL_NARRATOR_FALLBACK_ID
        {
            commercial_leak_count = commercial_leak_count.saturating_add(1);
        }

        entries.push(entry);
    }

    let compliant = blocked_count == 0 && commercial_leak_count == 0;

    LicensingComplianceReport {
        profile,
        compliant,
        commercial_leak_count,
        flagged_non_commercial_count,
        fallback_substituted_count,
        attribution_required_count,
        cleared_count,
        blocked_count,
        entries,
    }
}
