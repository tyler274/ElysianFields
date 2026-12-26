//! Multi-room dedicated Commander TCP server and matching client built on `std::net`
//! and `EFNT` framing with lobby admin authority, strict spectator redaction,
//! reconnect catchup, chess-clock turn timers, priority auto-yields, and deterministic
//! `.efreplay` JSONL recording.

#![forbid(unsafe_code)]

pub mod client;
pub mod protocol;
pub mod redaction;
pub mod replay;
pub mod room;
pub mod server;
pub mod showcase;

pub use client::DedicatedServerClient;
pub use protocol::{
    AutoYieldMode, CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg,
    DedicatedServerMsg, RoomId, RoomLobbySnapshot, RoomSeatView, RoomStatus, RoomSummary,
    SpectatorCardView, SpectatorSeatView, SpectatorTableSnapshot, SpectatorView,
    decode_client_frame, decode_server_frame, encode_client_frame, encode_server_frame,
    try_pop_client_frame, try_pop_server_frame,
};
pub use redaction::build_spectator_snapshot;
pub use replay::{
    REPLAY_FORMAT_VERSION, RecordedCommandInput, ReplayCommandRecord, ReplayError, ReplayFooter,
    ReplayHeader, ReplayLine, ReplayRecorder, ReplayVerificationReport, verify_efreplay_jsonl,
};
pub use server::{
    DEFAULT_MAX_CONNECTIONS, DEFAULT_MAX_ROOMS, DEFAULT_UNAUTH_IDLE_TIMEOUT,
    DedicatedCommanderServer, DedicatedServerConfig,
};
pub use showcase::{
    DedicatedServerShowcaseReport, showcase_dedicated_server, showcase_dedicated_server_json,
};
