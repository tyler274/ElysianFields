//! Authoritative hidden-information multiplayer Commander and PvPvE raid server.
//!
//! Built on headless Bevy `0.20.1` and `bevy_replicon 0.45.11`, routing every
//! client-bound projection strictly through `ef-mtg-politics` and `ef-roguelike-pvpve`
//! fog-of-war redaction.

pub mod plugin;
pub mod protocol;
pub mod server;

pub use plugin::{
    CommanderNetPlugin, PublicTableEntity, build_headless_net_app, register_shared_protocol,
    spawn_public_table_state, sync_public_table_state,
};
pub use protocol::{
    BetrayalModeFlag, CommanderNetCommand, NetCommandError, PublicTableState, SeatPrivateSnapshot,
};
pub use server::AuthoritativeServerState;
