//! Error types for the mana auto-tapper planner.

use thiserror::Error;

/// Errors returned by serialization or validation helpers.
#[derive(Debug, Error)]
pub enum AutoTapError {
    /// Failed to serialize or deserialize a preview or request as JSON.
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
}
