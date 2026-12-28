//! Real `std::net` `EFNT`-framed multi-client TCP pod server and non-blocking client
//! with seat authentication, reconnect tokens, and strictly per-seat snapshot fan-out.

#![forbid(unsafe_code)]

pub mod client;
pub mod cloud_run_keepalive;
pub mod codec;
pub mod server;
pub mod showcase;
pub mod types;

pub use client::LiveTcpClient;
pub use cloud_run_keepalive::{
    CLOUD_RUN_MAX_SESSION_TIMEOUT_MS, DEFAULT_BACKOFF_CAP_MS, DEFAULT_BACKOFF_INITIAL_MS,
    DEFAULT_HEARTBEAT_INTERVAL_MS, DEFAULT_IDLE_TIMEOUT_MS, DEFAULT_MAX_RECONNECT_ATTEMPTS,
    DEFAULT_PROACTIVE_RECONNECT_LEAD_MS, FrameGuardError, FrameHeaderPreview,
    KEEPALIVE_KANI_HARNESS_COUNT, KeepaliveAction, KeepaliveConfig, KeepaliveConfigError,
    KeepaliveScheduler, RESUME_REPLAY_WINDOW_SIZE, ReconnectBackoffState, ReconnectDecision,
    ResumeCursorGuard, ResumeSeqDecision, capped_exponential_backoff_ms, evaluate_resume_cursor,
    validate_frame_header_before_alloc,
};
pub use codec::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, FrameHeader, HEADER_LEN, HEADER_PREFIX_LEN,
    MAX_JSON_NESTING_DEPTH, MAX_PAYLOAD_BYTES, POD_SEAT_COUNT, PROTOCOL_VERSION, SERVER_SEAT_ID,
    TcpNetError, WireFrame, WireMessage, compute_frame_checksum, decode_raw_frame,
    decode_wire_frame, encode_raw_frame, encode_wire_frame, fnv1a_64, is_forbidden_display_char,
    try_pop_frame, validate_channel_id, validate_display_text, validate_json_nesting_depth,
    validate_seat_id,
};
pub use server::LiveTcpPodServer;
pub use showcase::{
    CommanderTcpNetShowcaseReport, run_commander_tcp_net_showcase,
    run_commander_tcp_net_showcase_json,
};
pub use types::{
    ClientNetEvent, DEFAULT_MAX_CONCURRENT_CONNECTIONS, DEFAULT_UNAUTH_IDLE_TIMEOUT, LobbySeat,
    LobbySnapshot, PodCommandHandler, ServerConfig, ServerLimits,
};
