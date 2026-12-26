//! Typed error surface for the release readiness gate orchestrator.

use thiserror::Error;

/// Errors raised when evaluating, serializing, or verifying a release gate scorecard.
#[derive(Debug, Error)]
pub enum ReleaseGateError {
    /// Release version token failed validation.
    #[error("invalid release version `{0}`")]
    InvalidVersion(String),
    /// Embedded or supplied ratchet JSON could not be parsed.
    #[error("invalid ratchet configuration: {0}")]
    InvalidRatchet(String),
    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Fail-closed gate rejection with ordered blocker diagnostics.
    #[error("release gate blocked by {count} blocker(s): {summary}")]
    Blocked {
        /// Total number of blocking findings.
        count: usize,
        /// Concise human-readable summary of blockers.
        summary: String,
    },
}
