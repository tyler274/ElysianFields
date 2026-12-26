//! Typed error definitions for the headless MTG Arena GUI state crate.

use thiserror::Error;

/// Errors returned by serialization or validation helpers in `ef-arena-gui-state`.
#[derive(Debug, Error)]
pub enum ArenaGuiError {
    /// Failed to serialize or deserialize a GUI state/view payload as JSON.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}
