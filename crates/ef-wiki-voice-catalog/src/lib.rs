#![forbid(unsafe_code)]
//! Reusable pure-Rust multi-wiki character voice-line catalog, polite harvest
//! guard, 24 kHz mono WAV normalization spec, transcript pairer, SHA-256
//! deduplicator, and dual-profile (`NonCommercial` vs `Commercial`) licensing
//! auditor.
//!
//! All library operations are strictly offline, pure-Rust, `#![forbid(unsafe_code)]`,
//! and `wasm32-unknown-unknown` compatible.

pub mod catalog;
pub mod hsr_manifest_bridge;
pub mod normalizer;
pub mod sources;
pub mod voice_licensing_and_fallback;

use thiserror::Error;

pub use catalog::{
    AuditFinding, AuditSeverity, COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME,
    COMMERCIAL_FALLBACK_NARRATOR_NAME, COMMERCIAL_FALLBACK_NARRATOR_UUID, CatalogAuditReport,
    DistributionProfile, DuplicateDigest, FranchiseHydrationStats, ResolvedVoiceBinding,
    VoiceCastEntry, VoiceCatalogManifest, VoiceClipRecord, VoiceSourceKind, audit_catalog,
    deduplicate_byte_payloads, deduplicate_clips_by_sha256, format_audit_text, is_valid_sha256_hex,
    resolve_voice_for_profile, resolve_voice_with_commercial_fallback, sha256_bytes, sha256_hex,
};
pub use hsr_manifest_bridge::{
    CommercialOnboardingStub, HsrCastEntry, HsrCastManifest, HsrManifestAuditReport,
    HsrManifestParseError, HsrVoiceType, audit_hsr_cast_manifest, audit_hsr_cast_manifest_yaml,
    contains_spoiler_token, find_missing_onboarding_speakers, format_hsr_manifest_audit_text,
    generate_hydrated_onboarding_stubs, onboarding_stub_to_voice_entry,
    parse_hsr_cast_manifest_yaml, render_onboarding_stubs_yaml, sanitize_text,
    to_voice_catalog_manifest,
};
pub use normalizer::{
    ClipMetrics, CloneClipQuality, DEFAULT_MAX_CLIPPED_RATIO, DEFAULT_MAX_SILENCE_RATIO,
    DEFAULT_MIN_SNR_DB, FfmpegCommandSpec, MAX_CLIP_DURATION_SECS, MIN_CLIP_DURATION_SECS,
    NormalizationSpec, QualityAssessment, QualityThresholds, TARGET_CHANNELS, TARGET_CODEC,
    TARGET_LOUDNESS_LUFS, TARGET_LRA_LU, TARGET_SAMPLE_RATE_HZ, TARGET_TRUE_PEAK_DBTP,
    TranscriptPair, build_ffmpeg_command, clean_wiki_transcript, format_ffmpeg_command_text,
    pair_transcript, render_shell_preview, score_clip,
};
pub use sources::{
    DEFAULT_MAX_PER_CHAR, HarvestPlan, HarvestPolicy, HarvestRequest, MAX_PER_CHAR_LIMIT,
    MIN_POLITE_DELAY_MS, WikiFranchise, WikiSourceDescriptor, all_source_descriptors,
    build_harvest_url, format_harvest_plan_text, format_sources_text, is_english_voice_filename,
    plan_harvest, source_descriptor,
};
pub use voice_licensing_and_fallback::{
    DEFAULT_OMNIVOICE_DESIGN_PROMPT, FallbackRouteKind, LicensedRouteFlags,
    LicensedVoiceResolution, NormalizedLicensedVoiceEntry, VOICE_LICENSING_KANI_HARNESS_COUNT,
    is_voice_metadata_spoiler_gated, normalize_licensed_voice_entry, resolve_licensed_route_flags,
    resolve_licensed_voice_route, scrub_voice_metadata_spoilers,
};

/// Typed errors returned by `ef-wiki-voice-catalog`.
#[derive(Debug, Error)]
pub enum VoiceCatalogError {
    /// Network harvesting was attempted while offline-by-default mode is active.
    #[error(
        "offline-by-default guard rejected harvest request; explicit online opt-in is required"
    )]
    OfflinePolicyRejected,

    /// Requested per-request delay violates the polite rate-limit floor.
    #[error(
        "polite rate limit floor violated: requested {requested_ms} ms, minimum is {floor_ms} ms"
    )]
    RateLimitTooLow {
        /// Delay requested by caller in milliseconds.
        requested_ms: u64,
        /// Minimum allowed delay in milliseconds.
        floor_ms: u64,
    },

    /// Requested clip cap per character is zero or exceeds the safety bound.
    #[error("invalid max_per_char value {requested}; must be within 1..={max}")]
    InvalidMaxPerChar {
        /// Value supplied by caller.
        requested: usize,
        /// Inclusive upper bound.
        max: usize,
    },

    /// Harvest policy omitted a non-empty User-Agent identifier.
    #[error("harvest policy user_agent must not be empty")]
    EmptyUserAgent,

    /// Harvest plan requested zero franchises.
    #[error("at least one wiki franchise must be specified")]
    EmptyFranchiseList,

    /// Invalid or empty character name / page template.
    #[error("invalid character identifier: {0}")]
    InvalidCharacterName(String),

    /// Unsafe or empty media path rejected before generating ffmpeg arguments.
    #[error("invalid media path '{path}': {reason}")]
    InvalidMediaPath {
        /// Rejected path string.
        path: String,
        /// Human-readable reason for rejection.
        reason: String,
    },

    /// Normalization parameters were invalid or non-finite.
    #[error("invalid normalization specification: {0}")]
    InvalidNormalizationSpec(String),

    /// Transcript pairing produced an empty clip id or cleaned transcript.
    #[error("invalid transcript pair: {0}")]
    InvalidTranscript(String),

    /// Wiki-cloned voice was resolved directly under `DistributionProfile::Commercial`.
    #[error(
        "commercial profile blocked cloned/non-commercial voice for speaker '{speaker_id}'; \
         use commercial fallback UUID {fallback_uuid} with design_prompt"
    )]
    CommercialClonedVoiceBlocked {
        /// Speaker identifier blocked by the commercial gate.
        speaker_id: String,
        /// Locked canonical fallback UUID.
        fallback_uuid: &'static str,
    },

    /// Wiki-cloned voice was missing `non_commercial_only: true`.
    #[error("wiki-cloned speaker '{speaker_id}' must set non_commercial_only=true")]
    ClonedVoiceMissingFlag {
        /// Speaker identifier violating the licensing invariant.
        speaker_id: String,
    },

    /// Cast entry omitted a required OmniVoice `design_prompt`.
    #[error("speaker '{speaker_id}' is missing a non-empty design_prompt")]
    MissingDesignPrompt {
        /// Speaker identifier missing a prompt.
        speaker_id: String,
    },

    /// Cast entry omitted or mismatched the locked commercial narrator fallback UUID.
    #[error(
        "speaker '{speaker_id}' commercial_fallback_uuid '{actual}' does not match locked UUID '{expected}'"
    )]
    InvalidCommercialFallback {
        /// Speaker identifier with invalid fallback UUID.
        speaker_id: String,
        /// Expected locked UUID.
        expected: &'static str,
        /// Actual value found on the entry.
        actual: String,
    },

    /// Manifest JSON serialization or deserialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Formats arbitrary UTF-8 text as pure ASCII by escaping non-ASCII code points
/// deterministically as `\u{XXXX}`.
#[must_use]
pub fn to_ascii_display(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            let code = u32::from(ch);
            out.push_str(&format!("\\u{{{code:04X}}}"));
        }
    }
    out
}
