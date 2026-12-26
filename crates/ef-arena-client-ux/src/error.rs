//! Typed error definitions for `ef-arena-client-ux`.

use thiserror::Error;

/// Errors returned by validation, navigation, or serialization helpers in `ef-arena-client-ux`.
#[derive(Debug, Error)]
pub enum ArenaClientUxError {
    /// Failed to serialize or deserialize a client UX payload as JSON.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    /// A zone drawer access violated hidden-information redaction rules.
    #[error("zone access denied: {reason}")]
    ZoneAccessDenied {
        /// Human-readable reason the zone cannot be opened.
        reason: String,
    },
    /// A lobby room creation form failed validation.
    #[error("invalid room configuration: {reason}")]
    InvalidRoomConfig {
        /// Human-readable validation failure.
        reason: String,
    },
    /// A target selection or modal action could not be completed.
    #[error("invalid interaction: {reason}")]
    InvalidInteraction {
        /// Human-readable explanation.
        reason: String,
    },
}
