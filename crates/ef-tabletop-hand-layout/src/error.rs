//! Typed errors for tabletop hand-fan layout and drag-to-cast interactions.

use thiserror::Error;

/// Errors emitted by [`crate::HandFanController`] and layout helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HandLayoutError {
    /// Attempted to drag a card that cannot currently be played or cast.
    #[error("card `{card_id}` is not playable ({reason_code})")]
    CardUnplayable {
        card_id: String,
        reason_code: &'static str,
    },
    /// Attempted to update or begin a drag with coordinates outside viewport bounds.
    #[error("viewport coordinate ({x_bps}, {y_bps}) is outside [0, 10000]")]
    CoordinateOutOfBounds { x_bps: i32, y_bps: i32 },
    /// Attempted to construct a hand layout with an invalid configuration.
    #[error("invalid hand fan configuration: {0}")]
    InvalidConfig(&'static str),
}
