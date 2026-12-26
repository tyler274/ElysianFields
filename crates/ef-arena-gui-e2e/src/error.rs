//! Typed error definitions for the 4-player loopback TCP Commander E2E harness.

use ef_commander_tcp_net::TcpNetError;
use thiserror::Error;

/// Errors returned by [`crate::LoopbackPodHarness`] and its audit helpers.
#[derive(Debug, Error)]
pub enum E2eError {
    /// Underlying TCP transport or framing error.
    #[error("tcp transport error: {0}")]
    Tcp(#[from] TcpNetError),
    /// Socket I/O error while injecting raw or adversarial frames.
    #[error("socket i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Failed to serialize or deserialize a command or snapshot JSON payload.
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
    /// Timed out waiting for an expected network event or session transition.
    #[error("timed out waiting for: {0}")]
    Timeout(String),
    /// Referenced seat index is not configured in this harness.
    #[error("unknown human seat index: {0}")]
    UnknownSeat(u8),
    /// Server rejected a command that was expected to succeed.
    #[error("seat {seat} command unexpectedly rejected: {reason}")]
    UnexpectedRejection {
        /// Offending seat index.
        seat: u8,
        /// Rejection explanation returned by the server.
        reason: String,
    },
    /// Server accepted a command that was expected to fail.
    #[error("seat {seat} command was expected to be rejected but succeeded")]
    ExpectedRejection {
        /// Seat index.
        seat: u8,
    },
    /// Server reported a transport or protocol error for a legitimate seat.
    #[error("seat {seat} received unexpected server error: {message}")]
    ServerError {
        /// Affected seat index.
        seat: u8,
        /// Server error text.
        message: String,
    },
    /// Wire-level hidden-information redaction check detected a leak.
    #[error("redaction violation: {0}")]
    RedactionViolation(String),
    /// Reconnect verification or digest check failed.
    #[error("reconnect invariant failed: {0}")]
    ReconnectMismatch(String),
    /// Harness configuration was invalid.
    #[error("invalid harness configuration: {0}")]
    InvalidConfig(String),
}
