//! Typed error definitions for the mulligan keep coach.

use thiserror::Error;

/// Errors returned by [`crate::MulliganKeepCoach`] validation and serialization.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoachError {
    /// Opening hand size must be between 4 and 7 cards inclusive for evaluation.
    #[error("unsupported hand size {size}; expected between {min} and {max} cards")]
    InvalidHandSize { size: usize, min: usize, max: usize },

    /// Requested bottom count exceeds the number of cards currently in hand.
    #[error("cannot bottom {bottom_count} cards from a {hand_size}-card hand")]
    InvalidBottomCount {
        bottom_count: usize,
        hand_size: usize,
    },

    /// Duplicate card identifier found inside a single hand snapshot.
    #[error("duplicate card id {card_id} in hand")]
    DuplicateCardId { card_id: u32 },

    /// JSON serialization or deserialization failure.
    #[error("snapshot JSON error: {0}")]
    Json(String),
}

impl From<serde_json::Error> for CoachError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value.to_string())
    }
}
