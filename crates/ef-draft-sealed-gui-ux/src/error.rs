//! Typed errors for the Booster Draft pod and Sealed Pool deckbuilder UI controller.

use ef_draft_sealed_engine::DraftEngineError;
use thiserror::Error;

/// Unified error type returned by `LimitedArenaController` and deckbuilder UI operations.
#[derive(Debug, Error)]
pub enum LimitedUiError {
    /// Underlying draft or sealed engine error.
    #[error(transparent)]
    Engine(#[from] DraftEngineError),
    /// Requested action requires an active Booster Draft pod.
    #[error("no active booster draft session")]
    DraftNotActive,
    /// Requested action requires a completed Booster Draft before building a deck.
    #[error("booster draft is not complete yet")]
    DraftNotComplete,
    /// Requested action requires an active Sealed or Draft deckbuilder state.
    #[error("no active limited deckbuilder session")]
    DeckbuilderNotActive,
    /// Seat index fell outside pod bounds.
    #[error("invalid seat index {seat} for pod of {seat_count} seats")]
    InvalidSeat {
        /// Zero-based seat index.
        seat: usize,
        /// Number of seats in the pod.
        seat_count: usize,
    },
    /// Attempted to lock a reserved pick when no card was reserved for the seat.
    #[error("seat {seat} has no reserved card to lock")]
    NoReservedCard {
        /// Zero-based seat index.
        seat: usize,
    },
    /// Referenced card UID was not present in the expected pack, pool, or zone.
    #[error("card uid {card_uid} not found in {zone}")]
    CardNotFound {
        /// Card instance UID.
        card_uid: u64,
        /// Human-readable zone name.
        zone: &'static str,
    },
    /// Constructed Limited deck failed the minimum 40-card legality requirement.
    #[error("limited deck too small: minimum {min} cards, got {actual}")]
    DeckTooSmall {
        /// Minimum required mainboard count.
        min: usize,
        /// Current mainboard count.
        actual: usize,
    },
    /// JSON serialization or deserialization failed.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
