#![forbid(unsafe_code)]
//! Typed error types for `ef-replicon-commander-sync`.

use ef_table_chat_whispers::SeatId;
use thiserror::Error;

/// Errors returned by visibility filter construction, delayed spectator buffering,
/// wire-byte leak audits, and action validation helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SyncError {
    /// A seat index was outside the 4-player Commander pod range (`0..4`).
    #[error("invalid seat index {index}: expected 0..4")]
    InvalidSeatIndex {
        /// Out-of-range seat value.
        index: u8,
    },
    /// An alliance whisper filter was built with fewer than two distinct seats.
    #[error("invalid alliance visibility set: {reason}")]
    InvalidAllianceFilter {
        /// Explanation of the invalid alliance mask.
        reason: String,
    },
    /// A secret canary byte sequence was found in an unauthorized client's outbound wire buffer.
    #[error(
        "zero-leak violation: canary `{label}` ({byte_len} bytes) leaked to client `{viewer}` at offset {offset}"
    )]
    CanaryLeak {
        /// Human-readable label identifying the leaked secret.
        label: String,
        /// Unauthorized viewer label (for example, `"seat-1"` or `"spectator"`).
        viewer: String,
        /// Byte offset inside the client's captured outbound wire stream.
        offset: usize,
        /// Length of the leaked canary sequence in bytes.
        byte_len: usize,
    },
    /// A Tier-3 server-only component was unexpectedly found with `Replicated`.
    #[error("tier-3 secret `{component}` carried Replicated on entity {entity_bits}")]
    Tier3Replicated {
        /// Short component type name.
        component: &'static str,
        /// Raw Bevy entity bits.
        entity_bits: u64,
    },
    /// A referenced seat does not exist in the active pod mapping.
    #[error("unknown seat {seat}")]
    UnknownSeat {
        /// Missing seat identifier.
        seat: SeatId,
    },
    /// JSON serialization or deserialization failure.
    #[error("json error: {0}")]
    Json(String),
}
