//! Typed error definitions for `ef-audiobook-cast-export`.

use ef_audio_director::AudioDirectorError;
use ef_audio_playback_bridge::AudioPlaybackError;
use ef_release_packager::PackagerError;
use ef_voice_cast_bridge::VoiceBridgeError;
use thiserror::Error;

/// Unified error type emitted by `calibre-studio` snapshot export, pronunciation
/// gap checking, checksum verification, and voice licensing enforcement.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudiobookExportError {
    /// Fail-closed commercial voice gate rejected one or more cast entries.
    #[error("commercial voice gate blocked {blocked_count} voice(s): {blocked_ids}")]
    CommercialGateBlocked {
        /// Number of blocked voice entries.
        blocked_count: usize,
        /// Comma-separated list of blocked speaker or asset identifiers.
        blocked_ids: String,
    },

    /// Canonical frame narrator entry is missing from the cast roster.
    #[error("missing canonical frame narrator entry (`narrator`) in cast manifest")]
    MissingNarratorEntry,

    /// Frame narrator entry does not match the locked canonical narrator UUID.
    #[error("narrator UUID mismatch: expected `{expected}`, got `{actual}`")]
    InvalidNarratorUuid {
        /// Expected locked canonical UUID.
        expected: &'static str,
        /// Actual UUID supplied by the cast manifest or snapshot.
        actual: String,
    },

    /// Frame narrator entry is illegally marked `non_commercial_only` or cloned.
    #[error("canonical frame narrator `{speaker_id}` must not be marked non-commercial or cloned")]
    NarratorMarkedNonCommercial {
        /// Offending speaker identifier.
        speaker_id: String,
    },

    /// A commercial fallback candidate lacks a required OmniVoice design prompt.
    #[error("missing OmniVoice design_prompt for commercial fallback of speaker `{speaker_id}`")]
    MissingDesignPrompt {
        /// Speaker identifier missing a design prompt.
        speaker_id: String,
    },

    /// A commercial fallback candidate lacks the locked canonical narrator fallback UUID.
    #[error(
        "invalid fallback narrator UUID `{actual}` for speaker `{speaker_id}` (expected `{expected}`)"
    )]
    InvalidFallbackNarrator {
        /// Speaker identifier with invalid fallback UUID.
        speaker_id: String,
        /// Expected canonical narrator UUID.
        expected: &'static str,
        /// Actual fallback UUID supplied.
        actual: String,
    },

    /// Requested speaker cue was absent from the licensed cast map.
    #[error("unknown speaker `{speaker_id}` referenced by chapter cue")]
    UnknownSpeaker {
        /// Missing speaker identifier.
        speaker_id: String,
    },

    /// Snapshot or manifest validation failed.
    #[error("invalid studio snapshot manifest: {reason}")]
    InvalidManifest {
        /// Human-readable validation error.
        reason: String,
    },

    /// Chapter cue or subtitle timeline validation failed.
    #[error("invalid chapter cue `{cue_id}`: {reason}")]
    InvalidCue {
        /// Offending cue identifier.
        cue_id: String,
        /// Human-readable explanation.
        reason: String,
    },

    /// Manifest SHA-256 digest failed format validation.
    #[error("invalid manifest SHA-256 digest `{digest}`")]
    InvalidChecksumFormat {
        /// Malformed digest string.
        digest: String,
    },

    /// Computed FIPS 180-4 SHA-256 digest did not match the declared `manifest_sha256`.
    #[error("manifest SHA-256 mismatch: expected `{expected}`, actual `{actual}`")]
    ChecksumMismatch {
        /// Digest declared inside the snapshot.
        expected: String,
        /// Digest recomputed from canonical payload JSON.
        actual: String,
    },

    /// JSON serialization or deserialization failed.
    #[error("JSON serialization error: {reason}")]
    Serialization {
        /// Diagnostic returned by `serde_json`.
        reason: String,
    },

    /// Propagated error from `ef-audio-director`.
    #[error("audio director error: {0}")]
    AudioDirector(#[from] AudioDirectorError),

    /// Propagated error from `ef-audio-playback-bridge`.
    #[error("audio playback bridge error: {0}")]
    PlaybackBridge(#[from] AudioPlaybackError),

    /// Propagated error from `ef-voice-cast-bridge`.
    #[error("voice cast bridge error: {0}")]
    VoiceBridge(#[from] VoiceBridgeError),

    /// Propagated error from `ef-release-packager`.
    #[error("release packager error: {0}")]
    Packager(#[from] PackagerError),
}
