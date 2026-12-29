//! Offline voice cast manifest and fail-fast commercial licensing resolver.

use std::collections::BTreeMap;

use ef_asset_baker::VoiceboxLineCue;
use ef_stage3d_core::{CastEntry, DistributionProfile, StageZone, VocalFx, VoiceBaseline};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default commercially-cleared fallback narrator profile identifier (Aha Narrator).
pub const DEFAULT_FALLBACK_NARRATOR_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

const FORBIDDEN_URL_SCHEMES: &[&str] = &[
    "http://", "https://", "ftp://", "file://", "ws://", "wss://",
];

/// Typed errors emitted by offline voice cast manifest validation and cue resolution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VoiceBridgeError {
    /// Requested `speaker_id` is absent from the offline voice manifest.
    #[error("missing speaker `{speaker_id}` in offline voice manifest")]
    MissingSpeaker {
        /// Unknown speaker identifier.
        speaker_id: String,
    },

    /// A non-commercial cloned voice entry lacks a required offline asset path.
    #[error("missing offline asset path for speaker `{speaker_id}`: {reason}")]
    MissingAssetPath {
        /// Speaker identifier missing an offline asset path.
        speaker_id: String,
        /// Explanation of why the asset path is required.
        reason: String,
    },

    /// Offline asset path failed repo-relative POSIX safety checks.
    #[error("invalid offline asset path `{path}` for speaker `{speaker_id}`: {reason}")]
    InvalidAssetPath {
        /// Speaker identifier owning the invalid path.
        speaker_id: String,
        /// Rejected path string.
        path: String,
        /// Validation failure reason.
        reason: &'static str,
    },

    /// Network URLs are strictly rejected during offline cue resolution.
    #[error("network resolution forbidden for speaker `{speaker_id}` (`{path}`)")]
    NetworkResolutionForbidden {
        /// Speaker identifier owning the network URI.
        speaker_id: String,
        /// Rejected URI string.
        path: String,
    },

    /// A commercial fallback routing lacked an OmniVoice design prompt.
    #[error("empty OmniVoice design prompt for commercial fallback of speaker `{speaker_id}`")]
    EmptyDesignPrompt {
        /// Speaker identifier missing a design prompt.
        speaker_id: String,
    },

    /// A commercial fallback routing lacked a valid narrator fallback profile ID.
    #[error("missing fallback narrator `{fallback_narrator_id}` for speaker `{speaker_id}`")]
    MissingFallbackNarrator {
        /// Speaker identifier requiring fallback routing.
        speaker_id: String,
        /// Missing or empty fallback narrator profile ID.
        fallback_narrator_id: String,
    },

    /// Invalid subtitle timeline or cue metadata.
    #[error("invalid voice bridge input: {reason}")]
    InvalidCueInput {
        /// Description of the invalid input condition.
        reason: String,
    },
}

/// Offline voice profile reference binding a speaker ID to local and fallback voice metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceProfileRef {
    /// Canonical speaker key (e.g. `"stelle"`, `"dan_heng"`, `"narrator"`).
    pub speaker_id: String,
    /// Human-readable display name for UI and subtitles.
    pub display_name: String,
    /// Local Voicebox profile UUID or stable identifier.
    pub profile_id: String,
    /// `true` when this voice is cloned from non-commercial source clips and must fall back under commercial builds.
    pub non_commercial_only: bool,
    /// OmniVoice synthesis design prompt used for commercial fallback or reference direction.
    pub omnivoice_design_prompt: String,
    /// Commercially-cleared narrator fallback profile ID.
    #[serde(default = "default_fallback_narrator_id")]
    pub fallback_narrator_id: String,
    /// Repo-relative POSIX path to the offline voice package archive or clip.
    #[serde(default)]
    pub offline_asset_path: Option<String>,
    /// Optional vocal delivery baseline inherited from Stage3D cast metadata.
    #[serde(default)]
    pub baseline: Option<VoiceBaseline>,
    /// Optional default stage blocking zone inherited from Stage3D cast metadata.
    #[serde(default)]
    pub default_stage_zone: Option<StageZone>,
}

impl VoiceProfileRef {
    /// Constructs a new [`VoiceProfileRef`] initialized with [`DEFAULT_FALLBACK_NARRATOR_ID`].
    pub fn new(
        speaker_id: impl Into<String>,
        display_name: impl Into<String>,
        profile_id: impl Into<String>,
        non_commercial_only: bool,
        omnivoice_design_prompt: impl Into<String>,
    ) -> Self {
        Self {
            speaker_id: speaker_id.into(),
            display_name: display_name.into(),
            profile_id: profile_id.into(),
            non_commercial_only,
            omnivoice_design_prompt: omnivoice_design_prompt.into(),
            fallback_narrator_id: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            offline_asset_path: None,
            baseline: None,
            default_stage_zone: None,
        }
    }

    /// Sets the offline repo-relative POSIX asset path.
    #[must_use]
    pub fn with_offline_asset_path(mut self, path: impl Into<String>) -> Self {
        self.offline_asset_path = Some(path.into());
        self
    }

    /// Overrides the fallback narrator profile ID.
    #[must_use]
    pub fn with_fallback_narrator_id(mut self, narrator_id: impl Into<String>) -> Self {
        self.fallback_narrator_id = narrator_id.into();
        self
    }

    /// Attaches Stage3D baseline and default stage zone hints.
    #[must_use]
    pub fn with_stage_defaults(mut self, baseline: VoiceBaseline, zone: StageZone) -> Self {
        self.baseline = Some(baseline);
        self.default_stage_zone = Some(zone);
        self
    }

    /// Bridges a [`CastEntry`] from `ef-stage3d-core` into a [`VoiceProfileRef`].
    pub fn from_cast_entry(
        entry: &CastEntry,
        display_name: impl Into<String>,
        omnivoice_design_prompt: impl Into<String>,
    ) -> Self {
        Self {
            speaker_id: entry.id.clone(),
            display_name: display_name.into(),
            profile_id: entry.voice_id.clone(),
            non_commercial_only: entry.non_commercial_only,
            omnivoice_design_prompt: omnivoice_design_prompt.into(),
            fallback_narrator_id: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            offline_asset_path: entry.voicebox_zip.clone(),
            baseline: Some(entry.baseline),
            default_stage_zone: Some(entry.default_stage_zone),
        }
    }
}

/// Resolution path selected for a voice cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceResolutionMode {
    /// Uses the local non-commercial cloned Voicebox profile asset.
    ClonedOfflineProfile,
    /// Redirected to OmniVoice design prompt with commercially-cleared narrator fallback.
    OmniVoiceDesignFallback,
    /// Uses a native commercially-cleared narrator/voice profile directly.
    NativeNarrator,
}

/// Output of resolving a speaker cue against an [`OfflineVoiceManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedVoiceCue {
    /// Canonical speaker ID requested.
    pub speaker_id: String,
    /// Display name for subtitles and stage UI.
    pub display_name: String,
    /// Active voice profile ID selected after licensing evaluation.
    pub resolved_profile_id: String,
    /// Verified local repo-relative POSIX asset path, cleared when commercial fallback applies.
    pub offline_asset_path: Option<String>,
    /// Active OmniVoice design prompt when fallback or prompt guidance applies.
    pub omnivoice_design_prompt: Option<String>,
    /// `true` if a non-commercial cloned voice was rerouted to the fallback narrator.
    pub fallback_applied: bool,
    /// Original profile's non-commercial restriction flag.
    pub non_commercial_only: bool,
    /// Selected resolution mode.
    pub mode: VoiceResolutionMode,
    /// Distribution profile enforced during resolution.
    pub distribution_profile: DistributionProfile,
    /// Default vocal FX preset associated with the resolved cue.
    pub vocal_fx: VocalFx,
}

/// Deterministic offline manifest indexed by `speaker_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineVoiceManifest {
    /// Ordered speaker-to-profile registry.
    pub profiles: BTreeMap<String, VoiceProfileRef>,
    /// Default fallback narrator profile identifier.
    #[serde(default = "default_fallback_narrator_id")]
    pub default_narrator_id: String,
}

impl Default for OfflineVoiceManifest {
    fn default() -> Self {
        Self::new()
    }
}

impl OfflineVoiceManifest {
    /// Creates an empty offline voice manifest using [`DEFAULT_FALLBACK_NARRATOR_ID`].
    pub fn new() -> Self {
        Self {
            profiles: BTreeMap::new(),
            default_narrator_id: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        }
    }

    /// Builds the canonical offline voice manifest covering core Astral Express,
    /// Belobog, Penacony, and frame narrator cast members.
    pub fn canonical() -> Self {
        let mut manifest = Self::new();
        let entries = [
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle-en-01",
                true,
                "alto female voice, calm grounded deadpan cadence, subtle dry wit",
            )
            .with_offline_asset_path("local_mirror/voices/stelle.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Low, StageZone::Center),
            VoiceProfileRef::new(
                "dan_heng",
                "Dan Heng",
                "vb-dan-heng-en-01",
                true,
                "baritone male voice, measured scholarly restraint, crisp articulation",
            )
            .with_offline_asset_path("local_mirror/voices/dan_heng.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Measured, StageZone::StageLeft),
            VoiceProfileRef::new(
                "march_7th",
                "March 7th",
                "vb-march-7th-en-01",
                true,
                "bright soprano female voice, lively inquisitive rhythm, warm energy",
            )
            .with_offline_asset_path("local_mirror/voices/march_7th.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Bright, StageZone::StageRight),
            VoiceProfileRef::new(
                "herta",
                "Herta",
                "vb-herta-en-01",
                true,
                "crisp aloof female voice, brisk detached genius cadence, sharp finality",
            )
            .with_offline_asset_path("local_mirror/voices/herta.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Brisk, StageZone::Upstage),
            VoiceProfileRef::new(
                "bronya",
                "Bronya",
                "vb-bronya-en-01",
                true,
                "composed mezzo-soprano female voice, steady diplomatic authority",
            )
            .with_offline_asset_path("local_mirror/voices/bronya.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Measured, StageZone::StageLeft),
            VoiceProfileRef::new(
                "seele",
                "Seele",
                "vb-seele-en-01",
                true,
                "fierce alto female voice, brisk blunt edge, decisive tempo",
            )
            .with_offline_asset_path("local_mirror/voices/seele.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Brisk, StageZone::StageRight),
            VoiceProfileRef::new(
                "firefly",
                "Firefly",
                "vb-firefly-en-01",
                true,
                "gentle lyric soprano female voice, earnest quiet resolve",
            )
            .with_offline_asset_path("local_mirror/voices/firefly.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Neutral, StageZone::Center),
            VoiceProfileRef::new(
                "sunday",
                "Sunday",
                "vb-sunday-en-01",
                true,
                "smooth tenor male voice, velvet ceremonial cadence, controlled poise",
            )
            .with_offline_asset_path("local_mirror/voices/sunday.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Measured, StageZone::Upstage),
            VoiceProfileRef::new(
                "narrator",
                "Aha Narrator",
                DEFAULT_FALLBACK_NARRATOR_ID,
                false,
                "wry cosmic storyteller baritone, clear windowpane diction, playful timing",
            )
            .with_offline_asset_path("local_mirror/voices/aha_narrator.voicebox.zip")
            .with_stage_defaults(VoiceBaseline::Measured, StageZone::OffstageNarrator),
        ];

        for entry in entries {
            manifest.insert(entry);
        }
        manifest
    }

    /// Inserts or replaces a profile keyed by its `speaker_id`.
    pub fn insert(&mut self, profile: VoiceProfileRef) {
        self.profiles.insert(profile.speaker_id.clone(), profile);
    }

    /// Returns the profile registered under `speaker_id`, if present.
    pub fn get(&self, speaker_id: &str) -> Option<&VoiceProfileRef> {
        self.profiles.get(speaker_id)
    }

    /// Number of profiles in the manifest.
    pub fn len(&self) -> usize {
        self.profiles.len()
    }

    /// `true` if the manifest has no registered profiles.
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }

    /// Sorted list of all registered speaker IDs.
    pub fn speaker_ids(&self) -> Vec<&str> {
        self.profiles.keys().map(String::as_str).collect()
    }

    /// Validates all registered profiles under both non-commercial and commercial resolution paths.
    pub fn validate_all(&self) -> Result<(), Vec<VoiceBridgeError>> {
        let mut errors = Vec::new();
        for speaker_id in self.profiles.keys() {
            if let Err(err) = resolve_voice_cue(self, speaker_id, false) {
                errors.push(err);
            }
            if let Err(err) = resolve_voice_cue(self, speaker_id, true) {
                errors.push(err);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// Resolves a speaker cue strictly offline against `manifest`.
///
/// Fails fast when `speaker_id` is absent, when an offline asset path is missing for a
/// non-commercial cloned voice, or when an asset path attempts traversal, absolute paths,
/// or network resolution. When `commercial == true` and the profile is marked
/// `non_commercial_only`, routes deterministically to the entry's OmniVoice design prompt
/// and `fallback_narrator_id`.
pub fn resolve_voice_cue(
    manifest: &OfflineVoiceManifest,
    speaker_id: &str,
    commercial: bool,
) -> Result<ResolvedVoiceCue, VoiceBridgeError> {
    let Some(profile) = manifest.get(speaker_id) else {
        return Err(VoiceBridgeError::MissingSpeaker {
            speaker_id: speaker_id.to_owned(),
        });
    };

    if let Some(path) = profile.offline_asset_path.as_deref() {
        validate_offline_asset_path(speaker_id, path)?;
    }

    let distribution_profile = if commercial {
        DistributionProfile::Commercial
    } else {
        DistributionProfile::NonCommercial
    };

    if profile.non_commercial_only && commercial {
        if profile.omnivoice_design_prompt.trim().is_empty() {
            return Err(VoiceBridgeError::EmptyDesignPrompt {
                speaker_id: speaker_id.to_owned(),
            });
        }
        let fallback_id = if profile.fallback_narrator_id.trim().is_empty() {
            manifest.default_narrator_id.trim()
        } else {
            profile.fallback_narrator_id.trim()
        };
        if fallback_id.is_empty() {
            return Err(VoiceBridgeError::MissingFallbackNarrator {
                speaker_id: speaker_id.to_owned(),
                fallback_narrator_id: profile.fallback_narrator_id.clone(),
            });
        }

        return Ok(ResolvedVoiceCue {
            speaker_id: profile.speaker_id.clone(),
            display_name: profile.display_name.clone(),
            resolved_profile_id: fallback_id.to_owned(),
            offline_asset_path: None,
            omnivoice_design_prompt: Some(profile.omnivoice_design_prompt.clone()),
            fallback_applied: true,
            non_commercial_only: true,
            mode: VoiceResolutionMode::OmniVoiceDesignFallback,
            distribution_profile,
            vocal_fx: VocalFx::None,
        });
    }

    if profile.non_commercial_only {
        let Some(asset_path) = profile.offline_asset_path.as_deref() else {
            return Err(VoiceBridgeError::MissingAssetPath {
                speaker_id: speaker_id.to_owned(),
                reason: "non-commercial cloned profile requires a local offline asset path"
                    .to_owned(),
            });
        };

        return Ok(ResolvedVoiceCue {
            speaker_id: profile.speaker_id.clone(),
            display_name: profile.display_name.clone(),
            resolved_profile_id: profile.profile_id.clone(),
            offline_asset_path: Some(asset_path.to_owned()),
            omnivoice_design_prompt: non_empty_owned(&profile.omnivoice_design_prompt),
            fallback_applied: false,
            non_commercial_only: true,
            mode: VoiceResolutionMode::ClonedOfflineProfile,
            distribution_profile,
            vocal_fx: VocalFx::None,
        });
    }

    let vocal_fx = if profile.default_stage_zone == Some(StageZone::OffstageNarrator) {
        VocalFx::AeonResonance
    } else {
        VocalFx::None
    };

    Ok(ResolvedVoiceCue {
        speaker_id: profile.speaker_id.clone(),
        display_name: profile.display_name.clone(),
        resolved_profile_id: profile.profile_id.clone(),
        offline_asset_path: profile.offline_asset_path.clone(),
        omnivoice_design_prompt: non_empty_owned(&profile.omnivoice_design_prompt),
        fallback_applied: false,
        non_commercial_only: false,
        mode: VoiceResolutionMode::NativeNarrator,
        distribution_profile,
        vocal_fx,
    })
}

/// Resolves a speaker cue using a strongly-typed [`DistributionProfile`].
pub fn resolve_voice_cue_for_profile(
    manifest: &OfflineVoiceManifest,
    speaker_id: &str,
    profile: DistributionProfile,
) -> Result<ResolvedVoiceCue, VoiceBridgeError> {
    resolve_voice_cue(
        manifest,
        speaker_id,
        profile == DistributionProfile::Commercial,
    )
}

/// Bridges a baked [`VoiceboxLineCue`] from `ef-asset-baker` through the offline manifest resolver.
pub fn resolve_baked_voicebox_cue(
    manifest: &OfflineVoiceManifest,
    cue: &VoiceboxLineCue,
    speaker_id: &str,
    profile: DistributionProfile,
) -> Result<ResolvedVoiceCue, VoiceBridgeError> {
    if cue.cue_filename.trim().is_empty() {
        return Err(VoiceBridgeError::MissingAssetPath {
            speaker_id: speaker_id.to_owned(),
            reason: "baked VoiceboxLineCue has an empty cue_filename".to_owned(),
        });
    }
    validate_offline_asset_path(speaker_id, &cue.cue_filename)?;

    let mut resolved = resolve_voice_cue_for_profile(manifest, speaker_id, profile)?;
    if !resolved.fallback_applied {
        resolved.offline_asset_path = Some(cue.cue_filename.clone());
    }
    Ok(resolved)
}

fn default_fallback_narrator_id() -> String {
    DEFAULT_FALLBACK_NARRATOR_ID.to_owned()
}

fn non_empty_owned(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn decode_percent_once(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn has_alternate_separator(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\\' | '\u{2044}'
                | '\u{2215}'
                | '\u{2216}'
                | '\u{29F5}'
                | '\u{FE68}'
                | '\u{FF0F}'
                | '\u{FF3C}'
        )
    })
}

fn validate_single_asset_path(
    speaker_id: &str,
    original_path: &str,
    candidate: &str,
) -> Result<(), VoiceBridgeError> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "path must not be empty",
        });
    }

    let lower = trimmed.to_ascii_lowercase();
    if FORBIDDEN_URL_SCHEMES
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        || lower.contains("://")
        || lower.starts_with("data:")
    {
        return Err(VoiceBridgeError::NetworkResolutionForbidden {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
        });
    }

    if candidate.contains('\0') {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "path must not contain NUL bytes",
        });
    }
    if candidate.chars().any(char::is_control) {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "path must not contain control characters",
        });
    }
    if candidate.chars().any(|c| {
        matches!(
            c,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
    }) {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "path must not contain invisible or bidi format characters",
        });
    }
    if has_alternate_separator(trimmed) {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "backslashes and alternate path separators are forbidden",
        });
    }
    if trimmed.starts_with('/') {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "absolute POSIX paths are forbidden",
        });
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "Windows drive-letter paths are forbidden",
        });
    }
    if trimmed.split('/').any(|segment| segment == "..") {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: original_path.to_owned(),
            reason: "parent directory traversal (`..`) is forbidden",
        });
    }
    Ok(())
}

fn validate_offline_asset_path(speaker_id: &str, path: &str) -> Result<(), VoiceBridgeError> {
    // Reject explicit encoded traversal tokens even when standalone or multi-encoded.
    let raw_lower = path.to_ascii_lowercase();
    for forbidden in [
        "%2e", "%2f", "%5c", "%00", "%252e", "%252f", "%255c", "%2500", "%3a",
    ] {
        if raw_lower.contains(forbidden) {
            return Err(VoiceBridgeError::InvalidAssetPath {
                speaker_id: speaker_id.to_owned(),
                path: path.to_owned(),
                reason: "percent-encoded traversal or separator sequences are forbidden",
            });
        }
    }

    validate_single_asset_path(speaker_id, path, path)?;

    // Iteratively percent-decode to block multi-layer obfuscated traversal/control bytes.
    let mut current = path.to_owned();
    for _ in 0..4 {
        let next = decode_percent_once(&current);
        if next == current {
            break;
        }
        validate_single_asset_path(speaker_id, path, &next)?;
        current = next;
    }

    // Fail closed if nested percent-encoding still mutates after bounded decoding passes.
    if decode_percent_once(&current) != current {
        return Err(VoiceBridgeError::InvalidAssetPath {
            speaker_id: speaker_id.to_owned(),
            path: path.to_owned(),
            reason: "excessive nested percent-encoding is forbidden",
        });
    }

    Ok(())
}
