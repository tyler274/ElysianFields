#![forbid(unsafe_code)]
//! Typed domain errors for `ef-table-chat-whispers`.

use crate::types::SeatId;
use thiserror::Error;

/// Errors emitted by configuration, validation, moderation, rate-limiting,
/// or serialization operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TableChatError {
    /// Seat index falls outside the 4-player Commander pod (`0..4`).
    #[error("invalid seat index {index}; expected 0..{max}")]
    InvalidSeat { index: u8, max: u8 },

    /// Ring buffer capacity must be at least 1.
    #[error("ring buffer capacity must be >= 1")]
    InvalidBufferCapacity,

    /// Message length limits must be at least 1.
    #[error("message length limits must be >= 1 (max_bytes={max_bytes}, max_chars={max_chars})")]
    InvalidMessageLimits { max_bytes: usize, max_chars: usize },

    /// Rate-limiter configuration is invalid.
    #[error("invalid rate limit config: {reason}")]
    InvalidRateLimitConfig { reason: String },

    /// Message text is empty or contains only whitespace.
    #[error("message text must not be empty")]
    EmptyMessage,

    /// Message exceeds configured byte or character limits.
    #[error("message too long (bytes={bytes}/{max_bytes}, chars={chars}/{max_chars})")]
    MessageTooLong {
        bytes: usize,
        max_bytes: usize,
        chars: usize,
        max_chars: usize,
    },

    /// Message contains disallowed control characters.
    #[error("message contains disallowed control character U+{code_point:04X}")]
    ControlCharacter { code_point: u32 },

    /// Message triggered the spoiler firewall.
    ///
    /// Deliberately avoids echoing the forbidden term in the error display text.
    #[error("message blocked by spoiler firewall (rule: {rule_id})")]
    SpoilerBlocked { rule_id: String },

    /// Whisper attempted with sender equal to recipient.
    #[error("cannot whisper to self ({seat})")]
    SelfWhisper { seat: SeatId },

    /// Whisper sender does not match `Whisper { from, .. }`.
    #[error("whisper sender mismatch: caller={caller}, channel_from={channel_from}")]
    WhisperSenderMismatch {
        caller: SeatId,
        channel_from: SeatId,
    },

    /// Alliance membership list is invalid (fewer than 2 unique seats or sender absent).
    #[error("invalid alliance channel: {reason}")]
    InvalidAlliance { reason: String },

    /// Sender is globally squelched by table moderation.
    #[error("seat {seat} is currently squelched")]
    SenderSquelched { seat: SeatId },

    /// Sender exhausted their integer token bucket.
    #[error("rate limit exceeded for {seat}; retry after {retry_after_ticks} ticks")]
    RateLimitExceeded {
        seat: SeatId,
        retry_after_ticks: u64,
    },

    /// Viewer attempted to mute themselves.
    #[error("seat {seat} cannot mute itself")]
    CannotMuteSelf { seat: SeatId },

    /// Timestamp tick moved backward relative to the previous event.
    #[error("non-monotonic tick: current={current}, previous={previous}")]
    NonMonotonicTick { current: u64, previous: u64 },

    /// Redaction invariant check failed.
    #[error("redaction invariant violation: {reason}")]
    RedactionViolation { reason: String },

    /// Invalid JSON payload or serialization failure.
    #[error("json error: {0}")]
    Json(String),
}
