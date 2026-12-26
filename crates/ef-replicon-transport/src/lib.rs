//! `EFNT`-framed non-blocking TCP and WebSocket-adapter transport plugins for
//! Bevy `0.20.1` and `bevy_replicon 0.45.11`.

#![forbid(unsafe_code)]

pub mod auth;
pub mod client;
pub mod error;
pub mod framing;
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
pub use server::{
    EfRepliconTcpServerPlugin, ServerTransportEvent, TcpServerConfig, TcpServerHandle,
};
pub use stats::{TransportStats, fnv1a_64_update};
pub use ws_adapter::{
    LoopbackWsClientEndpoint, LoopbackWsServerTransport, WebSocketFrameTransport, WsConnId,
    WsInboundFrame,
};
