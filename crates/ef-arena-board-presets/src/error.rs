//! Typed errors for board layout presets, zone browser, and token grouping.

use thiserror::Error;

/// Errors emitted by [`crate::BoardPresetsEngine`] and layout helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BoardPresetsError {
    /// Seat count is not valid for the selected camera preset.
    #[error("seat count {seat_count} is invalid for preset `{preset}`")]
    InvalidSeatCount {
        preset: &'static str,
        seat_count: u8,
    },
    /// Viewer seat index is out of bounds for the active seat count.
    #[error("viewer seat {viewer_seat} is out of bounds for seat count {seat_count}")]
    InvalidViewerSeat { viewer_seat: u8, seat_count: u8 },
    /// Generated layout failed non-overlapping or bounds validation.
    #[error("invalid layout geometry: {0}")]
    InvalidLayout(&'static str),
    /// Requested token group ID does not exist.
    #[error("unknown token group `{group_id}`")]
    UnknownTokenGroup { group_id: String },
    /// Snapshot serialization or deserialization failed.
    #[error("snapshot JSON error: {0}")]
    Json(String),
}
