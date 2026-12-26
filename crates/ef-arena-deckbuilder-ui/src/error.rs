//! Typed error definitions for `ef-arena-deckbuilder-ui`.

use ef_mtg_deckbuilder::DeckParseError;
use thiserror::Error;

/// Errors returned by deckbuilder UI state, serialization, and store helpers.
#[derive(Debug, Error)]
pub enum DeckbuilderUiError {
    /// Failed to serialize or deserialize a JSON payload.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Failed to parse an MTGA/Commander plain-text decklist.
    #[error("decklist parse error: {0}")]
    ParseDecklist(#[from] DeckParseError),

    /// Requested saved deck ID was not present in the store.
    #[error("saved deck `{deck_id}` was not found")]
    SavedDeckNotFound {
        /// Identifier that failed lookup.
        deck_id: String,
    },

    /// A non-empty deck name was required for a store or rename operation.
    #[error("deck name must not be empty")]
    EmptyDeckName,
}
