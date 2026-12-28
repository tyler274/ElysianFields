//! Framed 4-client + authoritative-server transport loop over `bevy_replicon` and `ef-net-session-sync`.
//!
//! Provides:
//! - Length-prefixed binary/JSON framed packet codec with version, seq/ack, seat ID, FNV-1a checksum, and strict bounds validation.
//! - Headless 4-client + authoritative-server loops for both 4-player Commander and 4-player PvPvE Trashy Raccoon betrayal.
//! - Token-verified reconnect delta catch-up to exact server state-digest parity.
//! - Deterministic SplitMix64 packet-loss, reorder, and duplicate chaos soak with NACK retransmission recovery.
#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod codec;
pub mod commander_reconnect_privacy;
pub mod fault;
pub mod pod;
pub mod soak;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    DEFAULT_MAX_FRAMES_PER_TICK, EfntBridgeConfig, EfntFrameDecodeResult, EfntInboundFrame,
    EfntOutboundFrame, EfntRepliconBridgeResource, EfntTransportRole, EfntTransportSystemSet,
    NetTransportRepliconBevyPlugin,
};

pub use codec::{
    CHANNEL_CONTROL, CHANNEL_PVPVE, CHANNEL_REPLICON, CHANNEL_SYNC, FRAME_MAGIC, FramedPacket,
    HEADER_LEN, MAX_PAYLOAD_BYTES, POD_SEAT_COUNT, PROTOCOL_VERSION, PacketHeader,
    PvPvERaidFramePayload, SERVER_SEAT_ID, TransportError, TransportPayload,
    compute_frame_checksum, decode_frame, decode_stream, encode_frame, encode_stream,
    validate_seat_id,
};
pub use commander_reconnect_privacy::{
    AuthoritativeSeatState, CommanderReconnectBundle, HiddenZoneExposureCounts,
    NET_RECONNECT_PRIVACY_KANI_HARNESS_COUNT, REPLAY_WINDOW_SIZE, RedactedReconnectSeat,
    SeqRejectReason, SeqReplayValidator, build_4seat_reconnect_bundle,
    compute_reconnect_hidden_counts, redact_seat_for_reconnect, validate_replay_window_seq,
};
pub use fault::{FaultConfig, FaultInjector, FaultStats, ReorderReceiver, SplitMix64};
pub use pod::{
    CommanderPodTransport, FOUR_SEATS, PvPvEPodTransport, RepliconBridgeStats,
    RepliconFramedBridge, SEAT_COMMANDERS, SEAT_NAMES, VirtualClientState,
    build_four_seat_commander_server, build_four_seat_zone_states, build_headless_client_app,
    compute_raid_state_digest, verify_commander_packet_redaction, verify_pvpve_frame_redaction,
};
pub use soak::{
    ChaosSeedMetrics, ChaosSoakSummary, CommanderSyncMetrics, DEFAULT_SOAK_SEEDS,
    NetTransportReport, PvPvETransportMetrics, ReconnectCatchUpMetrics, compute_report_digest,
    run_chaos_soak, run_chaos_soak_seed, run_commander_4p_loop, run_net_transport_showcase,
    run_net_transport_showcase_json, run_pvpve_betrayal_4p_loop, run_reconnect_catchup_scenario,
};
