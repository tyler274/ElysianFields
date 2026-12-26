//! Typed error definitions for `EFNT`-framed `bevy_replicon` TCP and WebSocket transports.

use std::io;

use ef_commander_tcp_net::TcpNetError;
use thiserror::Error;

/// Fail-closed error returned by framing, authentication, and transport operations.
#[derive(Debug, Error)]
pub enum TransportError {
    /// Underlying socket or adapter I/O failure.
    #[error("transport i/o error: {0}")]
    Io(#[from] io::Error),
    /// Outer `EFNT` framing error from `ef-commander-tcp-net`.
    #[error("efnt framing error: {0}")]
    Efnt(#[from] TcpNetError),
    /// Control envelope JSON serialization or deserialization failure.
    #[error("control json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Declared frame or payload size exceeded the configured DoS ceiling.
    #[error("frame size {actual} bytes exceeds max {max}")]
    FrameTooLarge {
        /// Declared or actual byte count.
        actual: usize,
        /// Configured ceiling.
        max: usize,
    },
    /// Inbound streaming buffer exceeded its configured memory ceiling.
    #[error("inbound buffer limit exceeded: {actual} bytes (max {max})")]
    BufferOverflow {
        /// Accumulated buffer byte count.
        actual: usize,
        /// Configured ceiling.
        max: usize,
    },
    /// Outer `EFNT` data envelope payload was too short to hold the channel ID prefix.
    #[error("data envelope too short: got {actual} bytes, minimum {min}")]
    DataEnvelopeTooShort {
        /// Actual payload byte count.
        actual: usize,
        /// Required header byte count inside the data payload.
        min: usize,
    },
    /// Inner `bevy_replicon` channel ID was outside the registered channel table.
    #[error("replicon channel id out of bounds: {channel} (max count {max_channels})")]
    ChannelOutOfBounds {
        /// Channel index received or requested.
        channel: usize,
        /// Total registered channels for this direction.
        max_channels: usize,
    },
    /// Frame claimed a sender seat ID inconsistent with the authenticated connection binding.
    #[error("spoofed seat id: connection bound to {expected}, frame claimed {claimed}")]
    SpoofedSeat {
        /// Server-authoritative seat assigned to the connection.
        expected: u8,
        /// Seat byte declared in the wire frame header.
        claimed: u8,
    },
    /// Handshake or reconnect token failed validation.
    #[error("authentication error: {0}")]
    Auth(#[from] AuthError),
    /// Invalid server or client transport configuration.
    #[error("invalid transport config: {0}")]
    InvalidConfig(String),
    /// Attempted to use a transport handle that is not running or connected.
    #[error("transport is not active: {0}")]
    NotActive(String),
    /// WebSocket adapter reported an unknown or closed connection handle.
    #[error("websocket connection unavailable: {conn_id}")]
    WsConnectionUnavailable {
        /// Adapter connection identifier.
        conn_id: u64,
    },
}

/// Server-authoritative handshake token and seat binding errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Token was empty or exceeded the maximum permitted byte length.
    #[error("invalid token format: {reason}")]
    InvalidTokenFormat {
        /// Human-readable reason.
        reason: String,
    },
    /// Token was not in the server's allowed pre-shared token list.
    #[error("unknown auth token")]
    UnknownToken,
    /// Token is already bound to another active connection.
    #[error("duplicate active auth token for seat {seat}")]
    DuplicateActiveToken {
        /// Seat currently holding the token.
        seat: u8,
    },
    /// Requested seat index is outside `0..max_seats`.
    #[error("invalid requested seat {seat} (max_seats {max_seats})")]
    InvalidSeat {
        /// Requested seat index.
        seat: u8,
        /// Configured seat ceiling.
        max_seats: u8,
    },
    /// Requested seat is already occupied by another player.
    #[error("seat {seat} is already occupied")]
    SeatOccupied {
        /// Occupied seat index.
        seat: u8,
    },
    /// No open seats remain in the session.
    #[error("all {max_seats} seats are occupied")]
    PodFull {
        /// Configured seat ceiling.
        max_seats: u8,
    },
    /// Reconnect token did not match any known seat binding.
    #[error("unknown reconnect token")]
    UnknownReconnectToken,
    /// Reconnect attempted while the bound seat is still actively connected.
    #[error("seat {seat} is already connected; cannot hijack active session")]
    SeatStillConnected {
        /// Currently active seat index.
        seat: u8,
    },
}
