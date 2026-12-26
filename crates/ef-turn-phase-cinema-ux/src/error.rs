//! Typed errors for the turn-phase cinema UX engine.

use thiserror::Error;

/// Errors emitted by `ef-turn-phase-cinema-ux` validation helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CinemaUxError {
    /// A card-flight duration was zero when `reduced_motion` was disabled.
    #[error("card flight duration must be non-zero unless reduced_motion is enabled")]
    ZeroFlightDuration,

    /// A popout duration was zero when `reduced_motion` was disabled.
    #[error("trigger popout duration must be non-zero unless reduced_motion is enabled")]
    ZeroPopoutDuration,

    /// Requested step index does not map to one of the 11 phase rail steps.
    #[error("invalid phase rail step index: {0}")]
    InvalidStepIndex(usize),

    /// Emote dispatch was rejected by the anti-spam rate limiter.
    #[error("emote rate-limited for seat {seat}; retry after {retry_after_ms} ms")]
    EmoteRateLimited { seat: u8, retry_after_ms: u64 },
}
