//! Typed errors emitted by the Booster Draft, Sealed Pool, and HSR Planar Set Draft engine.

use ef_hsr_sets::CardRarity;
use thiserror::Error;

/// Unified error type for pack collation, draft simulation, sealed validation, and reporting.
#[derive(Debug, Error)]
pub enum DraftEngineError {
    /// Draft or sealed configuration failed invariant checks.
    #[error("invalid configuration: {reason}")]
    InvalidConfig {
        /// Diagnostic explaining which parameter violated an invariant.
        reason: String,
    },
    /// Supplied card pool contained zero playable cards.
    #[error("card pool is empty")]
    EmptyPool,
    /// Strict collation could not satisfy a required rarity slot.
    #[error("missing {rarity:?} slot: need {required} distinct cards, found {available}")]
    MissingRaritySlot {
        /// Rarity tier that lacked sufficient cards.
        rarity: CardRarity,
        /// Minimum distinct cards required for the slot.
        required: usize,
        /// Available distinct cards of that rarity.
        available: usize,
    },
    /// Pack collation failed to build a complete 15-card booster.
    #[error("pack generation failed: {reason}")]
    PackGenerationFailed {
        /// Human-readable collation failure detail.
        reason: String,
    },
    /// Seat index fell outside the active pod bounds.
    #[error("invalid seat index {seat} for pod of {seat_count} seats")]
    InvalidSeat {
        /// Requested zero-based seat index.
        seat: usize,
        /// Total seats in the draft pod.
        seat_count: usize,
    },
    /// Operation requires an in-progress draft, but the draft has already finished.
    #[error("draft is already complete")]
    DraftAlreadyComplete,
    /// Operation requires a completed draft, but picks are still pending.
    #[error("draft is not complete yet")]
    DraftNotComplete,
    /// Seat currently has no pack waiting for a pick.
    #[error("seat {seat} has no pack available to pick from")]
    EmptyPackForSeat {
        /// Zero-based seat index.
        seat: usize,
    },
    /// Seat already submitted a pick for the current synchronized step.
    #[error("seat {seat} has already picked in the current turn")]
    SeatAlreadyPicked {
        /// Zero-based seat index.
        seat: usize,
    },
    /// Requested card UID was not present in the seat's current pack.
    #[error("card uid {card_uid} is not in seat {seat}'s current pack")]
    CardUidNotInPack {
        /// Zero-based seat index.
        seat: usize,
        /// Missing card instance UID.
        card_uid: u64,
    },
    /// Duplicate card UID detected during deck or pool validation.
    #[error("duplicate card uid {card_uid}")]
    DuplicateCardUid {
        /// Duplicated card instance UID.
        card_uid: u64,
    },
    /// Referenced card UID was not found in the sealed pool.
    #[error("card uid {card_uid} is not in the sealed pool")]
    CardNotInPool {
        /// Missing card instance UID.
        card_uid: u64,
    },
    /// Sealed pack count must be at least 1.
    #[error("invalid pack count: expected at least {expected}, got {actual}")]
    InvalidPackCount {
        /// Minimum expected pack count.
        expected: usize,
        /// Provided pack count.
        actual: usize,
    },
    /// Constructed Limited/Sealed deck fell below the 40-card minimum.
    #[error("sealed deck too small: minimum {min} cards, got {actual}")]
    SealedDeckTooSmall {
        /// Required minimum mainboard count.
        min: usize,
        /// Actual mainboard count.
        actual: usize,
    },
    /// Failed to serialize or bridge catalog records through `serde_json`.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
