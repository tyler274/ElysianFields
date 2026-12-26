//! Typed errors emitted by the deterministic voice and emote director.

use thiserror::Error;

/// Errors returned during configuration validation, tag validation, or snapshot serialization.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VoiceDirectorError {
    /// Director configuration contained an invalid bound or empty identifier.
    #[error("invalid voice director config: {reason}")]
    InvalidConfig {
        /// Human-readable explanation of the invalid field.
        reason: String,
    },

    /// Cue catalog contained an invalid cue or missing OmniVoice tag format.
    #[error("invalid voice cue `{cue_id}`: {reason}")]
    InvalidCue {
        /// Identifier of the offending cue.
        cue_id: String,
        /// Human-readable explanation of the failure.
        reason: String,
    },

    /// Snapshot deserialization or invariant validation failed.
    #[error("invalid snapshot state: {reason}")]
    InvalidSnapshot {
        /// Human-readable explanation of the snapshot violation.
        reason: String,
    },

    /// JSON serialization or deserialization failed.
    #[error("voice director json codec error: {0}")]
    JsonCodec(String),
}
