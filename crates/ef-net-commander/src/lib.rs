//! Authoritative hidden-information multiplayer Commander and PvPvE raid server.
//!
//! Built on headless Bevy `0.20.1` and `bevy_replicon 0.45.11`, routing every
//! client-bound projection strictly through `ef-mtg-politics` and `ef-roguelike-pvpve`
//! fog-of-war redaction.

#![forbid(unsafe_code)]

pub mod mechanics_sync;
pub mod plugin;
pub mod protocol;
pub mod server;
pub mod wire_frame_fow_and_reconnect_token_bounds;

pub use mechanics_sync::{
    MechanicsSyncController, ReplicatedMechanicsState, SpectatorMechanicsProjection,
    verify_reconnect_mechanics_parity, verify_spectator_zero_leak,
};
pub use plugin::{
    CommanderNetPlugin, PublicTableEntity, build_headless_net_app, register_shared_protocol,
    spawn_public_table_state, sync_public_table_state,
};
pub use protocol::{
    BetrayalModeFlag, CommanderNetCommand, NetCommandError, PublicTableState, SeatPrivateSnapshot,
};
pub use server::{AuthoritativeServerState, MAX_COMMAND_LOG_ENTRIES, MAX_ERROR_LOG_ENTRIES};
pub use wire_frame_fow_and_reconnect_token_bounds::{
    MAX_COMMANDER_WIRE_FRAME_BYTES, MAX_POD_SEATS, NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT,
    RECONNECT_TOKEN_LEN, WireFrameBoundsError, WireSequenceTracker, check_wire_frame_pure,
    constant_time_token_eq_32_pure, constant_time_token_eq_pure, is_zone_visibility_safe,
    validate_wire_frame_pure, verify_reconnect_token, verify_snapshot_zero_cross_seat_leak,
};
