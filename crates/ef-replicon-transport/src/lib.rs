//! `EFNT`-framed non-blocking TCP and WebSocket-adapter transport plugins for
//! Bevy `0.20.1` and `bevy_replicon 0.45.11`.

#![forbid(unsafe_code)]

pub mod auth;
pub mod client;
pub mod error;
pub mod framing;
pub mod replication_window_and_seat_filter_bounds;
pub mod server;
pub mod stats;
pub mod ws_adapter;

pub use auth::{AuthPolicy, AuthTable, MAX_TOKEN_BYTES, SeatBinding, SessionToken};
pub use client::{
    ClientTransportEvent, EfRepliconTcpClientPlugin, TcpClientConfig, TcpClientHandle,
};
pub use error::{AuthError, TransportError};
pub use framing::{
    ControlMessage, DATA_CHANNEL_PREFIX_LEN, DEFAULT_MAX_FRAME_BYTES,
    DEFAULT_MAX_INBOUND_BUFFER_BYTES, DecodedEnvelopeFrame, ENVELOPE_SERVER_SEAT_ID,
    MAX_FRAME_BYTES, RepliconEnvelope, decode_envelope_frame, encode_control_frame,
    encode_data_frame, try_pop_envelope, validate_max_frame_bytes, validate_max_seats,
    validate_replicon_channel,
};
pub use replication_window_and_seat_filter_bounds::{
    DEFAULT_REPLICATION_WINDOW, DEFAULT_TICK_PACKET_RATE_CAP, MAX_POD_SEAT_COUNT,
    MAX_REPLICATION_WINDOW, MAX_TICK_PACKET_RATE_CAP, MIN_REPLICATION_WINDOW,
    MIN_TICK_PACKET_RATE_CAP, REPLICON_BOUNDS_KANI_HARNESS_COUNT, RepliconBoundsError,
    VALID_SEAT_MASK, admit_tick_packets_bounded_pure, clamp_replication_window_pure,
    clamp_tick_packet_rate_cap_pure, private_zone_allowed_recipients_pure, seat_bit_pure,
    validate_seat_filter_mask_pure,
};
pub use server::{
    EfRepliconTcpServerPlugin, ServerTransportEvent, TcpServerConfig, TcpServerHandle,
};
pub use stats::{TransportStats, fnv1a_64_update};
pub use ws_adapter::{
    LoopbackWsClientEndpoint, LoopbackWsServerTransport, WebSocketFrameTransport, WsConnId,
    WsInboundFrame,
};
