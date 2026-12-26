//! Real `std::net` `EFNT`-framed multi-client TCP pod server and non-blocking client
//! with seat authentication, reconnect tokens, and strictly per-seat snapshot fan-out.

#![forbid(unsafe_code)]

pub mod client;
pub mod codec;
pub mod server;
pub mod showcase;
pub mod types;

pub use client::LiveTcpClient;
pub use codec::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, FrameHeader, HEADER_LEN, HEADER_PREFIX_LEN,
    MAX_PAYLOAD_BYTES, POD_SEAT_COUNT, PROTOCOL_VERSION, SERVER_SEAT_ID, TcpNetError, WireFrame,
    WireMessage, compute_frame_checksum, decode_raw_frame, decode_wire_frame, encode_raw_frame,
    encode_wire_frame, fnv1a_64, try_pop_frame, validate_channel_id, validate_seat_id,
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
