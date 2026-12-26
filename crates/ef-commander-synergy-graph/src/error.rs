//! Typed errors for the Commander synergy graph analyzer.

use thiserror::Error;

/// Errors returned when validating inputs or serializing synergy reports.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SynergyError {
    /// The deck name was empty or whitespace-only.
    #[error("deck name must not be empty")]
    EmptyDeckName,
    /// A card had an empty identifier.
    #[error("card id must not be empty")]
    EmptyCardId,
    /// A card had an empty display name.
    #[error("card '{card_id}' must have a non-empty name")]
    EmptyCardName { card_id: String },
    /// Two cards in the deck shared the same identifier.
    #[error("duplicate card id '{card_id}' in deck")]
    DuplicateCardId { card_id: String },
    /// A combo line had an empty identifier.
    #[error("combo id must not be empty")]
    EmptyComboId,
    /// A combo line had an invalid piece count (must be 2 or 3).
    #[error("combo '{combo_id}' must have 2 or 3 pieces, found {count}")]
    InvalidComboPieceCount { combo_id: String, count: usize },
    /// A combo line listed the same piece more than once.
    #[error("combo '{combo_id}' contains duplicate piece '{piece_id}'")]
    DuplicateComboPiece { combo_id: String, piece_id: String },
    /// A combo line had an out-of-range bracket impact (must be 1..=5).
    #[error("combo '{combo_id}' bracket impact {impact} is outside 1..=5")]
    InvalidBracketImpact { combo_id: String, impact: u8 },
    /// Two combo lines shared the same identifier.
    #[error("duplicate combo id '{combo_id}' in catalog")]
    DuplicateComboId { combo_id: String },
    /// JSON serialization or deserialization failed.
    #[error("json codec error: {message}")]
    JsonCodec { message: String },
}
