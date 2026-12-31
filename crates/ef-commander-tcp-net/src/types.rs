//! Core traits, lobby snapshots, server configuration, and non-blocking client events.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::codec::{MAX_PAYLOAD_BYTES, POD_SEAT_COUNT};

/// Public state of a single seat inside a multiplayer Commander pod lobby.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySeat {
    /// Seat index (`0..4`).
    pub seat: u8,
    /// Player or bot display name.
    pub name: String,
    /// Selected deck identifier.
    pub deck_id: String,
    /// Whether this seat currently has an active TCP connection.
    pub connected: bool,
    /// Whether this seat has marked itself ready.
    pub ready: bool,
    /// Whether this seat is controlled by an AI bot.
    pub is_bot: bool,
}

/// Public snapshot of the multiplayer pod lobby broadcast to all seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySnapshot {
    /// Identifier of this pod instance.
    pub pod_id: String,
    /// Maximum number of seats allowed in this pod (`1..=4`).
    pub max_seats: u8,
    /// Seat index currently recognized as lobby host, if any.
    pub host_seat: Option<u8>,
    /// Whether the match has started.
    pub match_started: bool,
    /// Ordered list of occupied/configured seats.
    pub seats: Vec<LobbySeat>,
}

/// Generic authoritative match handler driven by [`crate::LiveTcpPodServer`].
///
/// Decouples TCP framing, seat authentication, reconnect tokens, and per-seat
/// snapshot fan-out from the underlying rules engine.
pub trait PodCommandHandler: Send + 'static {
    /// Registers a player joining `seat` with `name` and `deck_id`.
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String>;
    /// Starts the match at the request of `requester_seat`.
    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String>;
    /// Requests a fresh rematch on a finished pod at the request of `requester_seat`.
    ///
    /// Default implementation fails closed so existing handlers remain source-compatible.
    fn on_request_rematch(&mut self, _requester_seat: u8) -> Result<(), String> {
        Err("rematch not supported by this handler".to_string())
    }
    /// Applies a gameplay command JSON submitted by `seat`.
    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String>;
    /// Produces the strictly redacted snapshot JSON visible exclusively to `seat`.
    fn snapshot_json_for_seat(&self, seat: u8) -> String;
    /// Returns the current public lobby snapshot.
    fn lobby_snapshot(&self) -> LobbySnapshot;
    /// Advances AI bot decisions if a bot holds priority; returns `true` if state changed.
    fn step_bots(&mut self) -> bool;
    /// Returns `true` once the match has transitioned out of the lobby phase.
    fn is_match_started(&self) -> bool;
    /// Notifies the handler that `seat` vacated its slot before the match started.
    ///
    /// Default implementation is a no-op so existing handlers remain source-compatible.
    fn on_leave(&mut self, _seat: u8) {}
    /// Validates and applies a lobby admin format/Rule-0 ruleset override JSON payload.
    ///
    /// Returns the normalized effective ruleset JSON to broadcast to all connected clients.
    fn on_update_ruleset(
        &mut self,
        _requester_seat: u8,
        _ruleset_json: &str,
    ) -> Result<String, String> {
        Err("ruleset overrides are not supported by this pod handler".to_owned())
    }
    /// Validates and accepts a custom deck JSON submission for `seat`.
    ///
    /// Returns `(deck_id, deck_name)` encoded as `"<deck_id>|<deck_name>"` or a JSON object.
    fn on_submit_custom_deck(
        &mut self,
        _seat: u8,
        _deck_json: &str,
    ) -> Result<(String, String), String> {
        Err("custom deck submissions are not supported by this pod handler".to_owned())
    }
    /// Returns the current effective ruleset JSON to sync to newly joined or reconnected clients.
    fn ruleset_json(&self) -> Option<String> {
        None
    }
}

/// Default maximum concurrent TCP connections permitted by [`crate::LiveTcpPodServer`].
pub const DEFAULT_MAX_CONCURRENT_CONNECTIONS: usize = 32;

/// Default idle timeout for unauthenticated TCP connections.
pub const DEFAULT_UNAUTH_IDLE_TIMEOUT: Duration = Duration::from_secs(5);

/// Connection-rate and idle-timeout safeguards for [`crate::LiveTcpPodServer`].
///
/// Kept separate from [`ServerConfig`] so existing exhaustive `ServerConfig { ... }`
/// initializers remain source-compatible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerLimits {
    /// Maximum concurrent TCP connections accepted by the server (including unauthenticated).
    pub max_concurrent_connections: usize,
    /// Idle timeout before unauthenticated or partial-frame connections are reaped.
    pub unauth_idle_timeout: Duration,
}

impl Default for ServerLimits {
    fn default() -> Self {
        Self {
            max_concurrent_connections: DEFAULT_MAX_CONCURRENT_CONNECTIONS,
            unauth_idle_timeout: DEFAULT_UNAUTH_IDLE_TIMEOUT,
        }
    }
}

/// Configuration for [`crate::LiveTcpPodServer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// Pod identifier echoed in lobby snapshots.
    pub pod_id: String,
    /// Maximum seats permitted (`1..=4`).
    pub max_seats: u8,
    /// Maximum allowed JSON payload length in bytes per `EFNT` frame.
    pub max_payload_bytes: usize,
    /// Idle poll sleep interval for the non-blocking reactor loop.
    pub poll_interval: Duration,
    /// Minimum interval between bot driver ticks while a match is active.
    pub bot_step_interval: Duration,
    /// Maximum consecutive bot steps executed per tick to prevent starvation.
    pub max_bot_steps_per_tick: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            pod_id: "commander-pod-1".to_string(),
            max_seats: POD_SEAT_COUNT as u8,
            max_payload_bytes: MAX_PAYLOAD_BYTES,
            poll_interval: Duration::from_millis(2),
            bot_step_interval: Duration::from_millis(25),
            max_bot_steps_per_tick: 8,
        }
    }
}

/// Non-blocking events polled by a frontend loop (such as a Bevy `Update` system).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientNetEvent {
    /// Initial join succeeded and assigned a seat plus reconnect token.
    Connected {
        /// Assigned seat index (`0..4`).
        seat: u8,
        /// Unique secret reconnect token for this seat.
        reconnect_token: String,
        /// Lobby snapshot immediately after joining.
        lobby: LobbySnapshot,
    },
    /// Token-verified reconnect succeeded and optionally delivered a catch-up snapshot.
    Reconnected {
        /// Reclaimed seat index (`0..4`).
        seat: u8,
        /// Active reconnect token for this seat.
        reconnect_token: String,
        /// Current lobby snapshot.
        lobby: LobbySnapshot,
        /// Whether the match is currently underway.
        match_started: bool,
        /// Latest redacted snapshot JSON for this seat if the match has started.
        snapshot_json: Option<String>,
    },
    /// Updated lobby snapshot broadcast.
    LobbyUpdated(LobbySnapshot),
    /// Match began; carries this seat's strictly redacted initial snapshot.
    MatchStarted {
        /// Strictly per-seat redacted initial snapshot JSON.
        snapshot_json: String,
    },
    /// Updated strictly per-seat redacted snapshot emitted after a command or bot step.
    Snapshot {
        /// Monotonic authoritative server sequence number.
        seq: u64,
        /// Strictly per-seat redacted snapshot JSON.
        snapshot_json: String,
    },
    /// Authoritative rejection of a submitted command or start request.
    CommandRejected {
        /// Human-readable explanation suitable for a UI toast.
        reason: String,
    },
    /// Broadcast announcing the active lobby format and Rule-0 overrides.
    RulesetUpdated {
        /// Effective ruleset JSON payload.
        ruleset_json: String,
    },
    /// Broadcast confirming a player's custom deck passed format legality validation.
    CustomDeckAccepted {
        /// Seat index whose custom deck was accepted.
        seat: u8,
        /// Assigned deck identifier slug.
        deck_id: String,
        /// Human-readable deck title.
        deck_name: String,
    },
    /// Another seated player disconnected.
    PeerDisconnected {
        /// Seat index that disconnected.
        seat: u8,
    },
    /// A previously disconnected seated player reconnected.
    PeerReconnected {
        /// Seat index that reconnected.
        seat: u8,
    },
    /// Seat-authenticated Politics deal/goad/crown action broadcast to all seats.
    PoliticsBroadcast {
        /// Authenticated originating seat index (`0..4`).
        from_seat: u8,
        /// Validated JSON object payload emitted by `from_seat`.
        payload_json: String,
    },
    /// Response to a previously sent keepalive ping.
    Pong {
        /// Echoed nonce.
        nonce: u64,
    },
    /// Server-side error notification.
    Error {
        /// Human-readable error message.
        message: String,
    },
    /// Local transport disconnected from the server.
    Disconnected {
        /// Human-readable disconnect reason.
        reason: String,
    },
}
