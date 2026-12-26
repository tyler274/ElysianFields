//! Typed errors for the Best-of-3 sideboarding UX controller.

use thiserror::Error;

use crate::legality::LegalityIssue;
use crate::types::{Bo3Phase, SeatId};

/// Errors returned by [`crate::Bo3SideboardController`] operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SideboardError {
    /// Operation is only valid while in the sideboarding phase.
    #[error("operation requires Sideboarding phase, currently in {0:?}")]
    NotSideboardingPhase(Bo3Phase),

    /// Operation is only valid while in the Play/Draw choice phase.
    #[error("operation requires PlayDrawChoice phase, currently in {0:?}")]
    NotPlayDrawPhase(Bo3Phase),

    /// Operation is only valid while a game is ready to be played.
    #[error("operation requires ReadyToPlayGame phase, currently in {0:?}")]
    NotReadyToPlayPhase(Bo3Phase),

    /// Seat has already locked in its sideboard submission for this game.
    #[error("seat {0} has already submitted its sideboard for this game")]
    SeatAlreadySubmitted(SeatId),

    /// Seat is not the authorized Play/Draw chooser for this game.
    #[error("seat {actual} cannot choose Play/Draw; expected {expected}")]
    NotPlayDrawChooser {
        /// Seat that attempted the choice.
        actual: SeatId,
        /// Seat authorized to choose.
        expected: SeatId,
    },

    /// Requested swap count must be at least 1.
    #[error("swap count must be positive, got 0")]
    ZeroSwapCount,

    /// Card name was empty or whitespace-only.
    #[error("card name must not be empty")]
    EmptyCardName,

    /// Card metadata was not found in the registered catalog.
    #[error("unknown card metadata for '{0}'")]
    UnknownCard(String),

    /// Deck does not contain enough copies of a card in the requested zone.
    #[error(
        "insufficient copies of '{card}' in {zone}: requested {requested}, available {available}"
    )]
    InsufficientCopies {
        /// Card name.
        card: String,
        /// Zone name (`mainboard` or `sideboard`).
        zone: &'static str,
        /// Requested quantity.
        requested: u32,
        /// Available quantity.
        available: u32,
    },

    /// Swap pair referenced the same card for both out and in.
    #[error("swap pair must specify distinct out and in cards, got '{0}'")]
    IdenticalSwapPair(String),

    /// Companion declaration referred to a card that is not a known Companion.
    #[error("card '{0}' is not a recognized companion")]
    NotACompanion(String),

    /// Companion declaration referred to a card not present in the sideboard.
    #[error("companion '{0}' must be present in the sideboard to be declared")]
    CompanionNotInSideboard(String),

    /// Undo stack for the requested seat is empty.
    #[error("no sideboard operations to undo for seat {0}")]
    NothingToUndo(SeatId),

    /// Manual submission failed deck legality or companion validation.
    #[error("sideboard submission for seat {seat} is illegal ({} issue(s))", issues.len())]
    IllegalDeck {
        /// Seat that attempted submission.
        seat: SeatId,
        /// All detected legality and companion issues.
        issues: Vec<LegalityIssue>,
    },

    /// JSON serialization or deserialization failed.
    #[error("json codec error: {0}")]
    Json(String),

    /// Match is already complete; no further game results or choices are accepted.
    #[error("match is already complete")]
    MatchComplete,
}
