//! Typed errors emitted by library choice and reveal modals.

use thiserror::Error;

/// Errors returned by [`crate::LibraryModalController`] and individual modals.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LibraryModalError {
    /// No modal is currently active or the active modal has a different kind.
    #[error("no matching active modal (expected {expected})")]
    NoMatchingModal { expected: &'static str },
    /// Input cards contained a duplicate card identifier.
    #[error("duplicate card id `{card_id}`")]
    DuplicateCardId { card_id: String },
    /// Referenced card identifier is not present in the modal's card pool.
    #[error("card `{card_id}` was not found in this modal")]
    CardNotFound { card_id: String },
    /// Target index for reordering is out of bounds.
    #[error("index {index} is out of bounds for length {len}")]
    IndexOutOfBounds { index: usize, len: usize },
    /// Card conservation invariant failed before commit.
    #[error("card conservation violation: {reason}")]
    ConservationViolation { reason: String },
    /// London mulligan confirm attempted with the wrong number of selected bottom cards.
    #[error("must select exact count {required} cards for bottom, got {selected}")]
    MulliganSelectionMismatch { required: usize, selected: usize },
    /// Mulligan count exceeds opening hand size.
    #[error("mulligan count {required} exceeds opening hand size {hand_size}")]
    InvalidMulliganCount { required: usize, hand_size: usize },
    /// Tutor target does not satisfy the searching effect's predicate.
    #[error("card `{card_id}` is not a legal target for predicate `{predicate_label}`")]
    IllegalTutorTarget {
        card_id: String,
        predicate_label: String,
    },
    /// Tutor attempted to confirm without selecting a card or failing to find.
    #[error("no tutor card selected")]
    NoTutorSelection,
    /// CR 701.19b fail-to-find is illegal when searching unconditionally in a non-empty library.
    #[error("cannot fail to find for unconstrained search on a non-empty library")]
    FailToFindNotAllowed,
    /// Tutor selection exceeded the allowed maximum pick count.
    #[error("tutor allows at most {max_picks} pick(s)")]
    TutorPickLimitExceeded { max_picks: usize },
    /// Cascade resolution attempted while still revealing cards.
    #[error("cascade is still revealing; call reveal_until_hit or finish flipping first")]
    CascadeStillRevealing,
    /// Cascade has already been resolved.
    #[error("cascade has already been resolved")]
    CascadeAlreadyResolved,
    /// Attempted to cast a cascade hit when no eligible card was hit.
    #[error("cannot cast cascade card because no nonland card with MV < {cascade_mv} was hit")]
    NoCascadeHit { cascade_mv: u8 },
}
