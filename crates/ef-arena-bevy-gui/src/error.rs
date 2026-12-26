//! Typed error definitions for the Bevy 4-player MTG Arena Commander GUI crate.

use ef_commander_live_session::SessionError;
use ef_commander_tcp_net::TcpNetError;
use thiserror::Error;

/// Errors returned by launch, server, network, or serialization operations.
#[derive(Debug, Error)]
pub enum ArenaGuiError {
    /// Failed to initialize an authoritative Commander live session.
    #[error("session error: {0}")]
    Session(#[from] SessionError),
    /// Failed to bind, connect, or exchange frames over the EFNT TCP layer.
    #[error("network error: {0}")]
    Network(#[from] TcpNetError),
    /// Failed to serialize or deserialize protocol/view JSON payloads.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Launch or server configuration parameter was invalid.
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    /// Authoritative server or local rules engine rejected a command.
    #[error("command rejected: {0}")]
    CommandRejected(String),
    /// Native window creation or event loop failure.
    #[error("window error: {0}")]
    Window(String),
}
