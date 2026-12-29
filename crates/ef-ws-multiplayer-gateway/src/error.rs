//! Typed errors for the WebSocket multiplayer gateway and static web server.

use thiserror::Error;

/// Errors returned by gateway startup, framing, routing, and showcase helpers.
#[derive(Debug, Error)]
pub enum GatewayError {
    /// Underlying socket or filesystem I/O failure.
    #[error("gateway i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Invalid configuration supplied to the gateway.
    #[error("invalid gateway configuration: {0}")]
    InvalidConfig(String),
    /// WebSocket frame or handshake protocol violation.
    #[error("websocket protocol error: {0}")]
    WebSocket(String),
    /// Upstream `EFNT` TCP codec failure.
    #[error("upstream efnt error: {0}")]
    Upstream(#[from] ef_commander_tcp_net::TcpNetError),
    /// JSON serialization or deserialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Showcase or bridge coordination failure.
    #[error("gateway error: {0}")]
    Other(String),
}
