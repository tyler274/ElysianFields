#![forbid(unsafe_code)]
//! Bevy `0.20.1` + `bevy_replicon 0.45.11` dedicated server plugin combining:
//! - `RepliconPlugins` (server-authority role in `PostUpdate`)
//! - [`EfRepliconTcpServerPlugin`] (non-blocking `EFNT`-framed TCP & WebSocket-adapter transport)
//! - [`CommanderRepliconSyncPlugin`] (3-tier visibility, `SeatVisibilityFilter`, and action validator)
//!
//! # Security Architecture
//! - Authenticated transport clients (`ServerTransportEvent::ClientAuthenticated` /
//!   `ClientReconnected`) are bound to immutable [`ClientSeat`] + [`AuthorizedClient`] markers
//!   only when `seat < 4`; invalid seats fail closed and are never granted [`ClientSeat`].
//! - Tier-3 server-only room secrets ([`DedicatedServerAdminSecret`]) are never registered for
//!   replication and have any accidental [`Replicated`] marker stripped before `ServerSystems::Send`.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_replicon_commander_sync::{ClientSeat, CommanderRepliconSyncPlugin, SeatVisibilityFilter};
use ef_replicon_transport::{EfRepliconTcpServerPlugin, ServerTransportEvent, TcpServerConfig};
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SeatId};
use serde::{Deserialize, Serialize};

use crate::server::DEFAULT_MAX_ROOMS;

/// Tier-1 replicated summary of a dedicated server room visible to all seats and spectators.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DedicatedRoomSummary {
    /// Logical room identifier.
    pub room_id: String,
    /// Human-readable room phase label.
    pub status_label: String,
    /// Current seated player count.
    pub seated_count: u8,
    /// Active spectator count.
    pub spectator_count: u16,
    /// Maximum allowed seats in this room.
    pub max_seats: u8,
}

/// Tier-3 server-only dedicated room admin token.
///
/// MUST NEVER be registered for replication or carry [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct DedicatedServerAdminSecret {
    /// Logical room identifier.
    pub room_id: String,
    /// Secret admin authorization material that must never appear on any client wire.
    pub admin_token_secret: String,
}

/// Configuration for [`DedicatedServerRepliconPlugin`].
#[derive(Debug, Clone)]
pub struct DedicatedServerRepliconConfig {
    /// Optional startup TCP listener configuration bound by [`EfRepliconTcpServerPlugin`].
    pub tcp_config: Option<TcpServerConfig>,
    /// Maximum concurrent rooms tracked by this server instance.
    pub max_rooms: usize,
    /// Human-readable server label.
    pub server_label: String,
}

impl Default for DedicatedServerRepliconConfig {
    fn default() -> Self {
        Self {
            tcp_config: None,
            max_rooms: DEFAULT_MAX_ROOMS,
            server_label: "ef-dedicated-replicon-server".to_owned(),
        }
    }
}

impl DedicatedServerRepliconConfig {
    /// Creates a headless config with no bound TCP socket (bind later via `TcpServerHandle`).
    #[must_use]
    pub fn headless() -> Self {
        Self::default()
    }

    /// Creates a config that binds `tcp_config` automatically during plugin setup.
    #[must_use]
    pub fn with_tcp(tcp_config: TcpServerConfig) -> Self {
        Self {
            tcp_config: Some(tcp_config),
            ..Self::default()
        }
    }
}

/// Server-side runtime counters maintained by [`DedicatedServerRepliconPlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct DedicatedServerRepliconState {
    /// Server label.
    pub server_label: String,
    /// Configured maximum concurrent rooms.
    pub max_rooms: usize,
    /// Monotonic Bevy ticks processed.
    pub tick_count: u64,
    /// Authenticated seat bindings applied from `ServerTransportEvent`.
    pub seats_authorized: u64,
    /// Rejected out-of-range seat bindings (failed closed without `ClientSeat`).
    pub invalid_seat_bindings_rejected: u64,
    /// Reconnects observed via `ServerTransportEvent::ClientReconnected`.
    pub reconnects_observed: u64,
    /// Disconnects observed via `ServerTransportEvent::ClientDisconnected`.
    pub disconnects_observed: u64,
    /// Accidental `Replicated` markers stripped from Tier-3 [`DedicatedServerAdminSecret`].
    pub tier3_admin_secrets_stripped: u64,
}

impl DedicatedServerRepliconState {
    /// Initializes runtime state from `config`.
    #[must_use]
    pub fn from_config(config: &DedicatedServerRepliconConfig) -> Self {
        Self {
            server_label: config.server_label.clone(),
            max_rooms: config.max_rooms,
            tick_count: 0,
            seats_authorized: 0,
            invalid_seat_bindings_rejected: 0,
            reconnects_observed: 0,
            disconnects_observed: 0,
            tier3_admin_secrets_stripped: 0,
        }
    }
}

/// Shared replication protocol plugin registering dedicated-server Tier-1 components.
///
/// [`DedicatedServerAdminSecret`] (Tier-3) is intentionally NEVER registered here.
pub struct DedicatedServerProtocolPlugin;

impl Plugin for DedicatedServerProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<DedicatedRoomSummary>();
    }
}

/// Authoritative dedicated server Bevy `0.20.1` + `bevy_replicon 0.45.11` plugin.
///
/// Wires `RepliconPlugins` (server role), [`EfRepliconTcpServerPlugin`], and
/// [`CommanderRepliconSyncPlugin`] into a single composable plugin.
#[derive(Debug, Clone, Default)]
pub struct DedicatedServerRepliconPlugin {
    /// Plugin startup configuration.
    pub config: DedicatedServerRepliconConfig,
}

impl DedicatedServerRepliconPlugin {
    /// Creates a headless dedicated server plugin with default settings.
    #[must_use]
    pub fn headless() -> Self {
        Self::default()
    }

    /// Creates a dedicated server plugin from `config`.
    #[must_use]
    pub fn new(config: DedicatedServerRepliconConfig) -> Self {
        Self { config }
    }
}

impl Plugin for DedicatedServerRepliconPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ServerPlugin>() {
            app.add_plugins(RepliconPlugins.set(ServerPlugin::new(PostUpdate)));
        }
        if !app.is_plugin_added::<EfRepliconTcpServerPlugin>() {
            let transport = match self.config.tcp_config.clone() {
                Some(cfg) => EfRepliconTcpServerPlugin::with_config(cfg),
                None => EfRepliconTcpServerPlugin::new(),
            };
            app.add_plugins(transport);
        }
        if !app.is_plugin_added::<CommanderRepliconSyncPlugin>() {
            app.add_plugins(CommanderRepliconSyncPlugin);
        }
        app.add_plugins(DedicatedServerProtocolPlugin)
            .insert_resource(DedicatedServerRepliconState::from_config(&self.config))
            .add_systems(
                PreUpdate,
                bind_transport_clients_to_seats.after(ServerSystems::ReceivePackets),
            )
            .add_systems(Update, tick_dedicated_server_state)
            .add_systems(
                PostUpdate,
                audit_dedicated_tier3_admin_secrets.before(ServerSystems::Send),
            );
    }
}

/// Bridges `ServerTransportEvent` authentication/reconnection events into immutable
/// [`ClientSeat`] and [`AuthorizedClient`] markers for `bevy_replicon` visibility enforcement.
///
/// Any seat index outside `0..4` fails closed without attaching [`ClientSeat`] or
/// [`AuthorizedClient`].
pub fn bind_transport_clients_to_seats(
    mut commands: Commands,
    mut events: MessageReader<ServerTransportEvent>,
    mut state: ResMut<DedicatedServerRepliconState>,
) {
    for ev in events.read() {
        match *ev {
            ServerTransportEvent::ClientAuthenticated { seat, entity, .. } => {
                if seat < COMMANDER_SEAT_COUNT
                    && let Ok(seat_id) = SeatId::new(seat)
                {
                    commands
                        .entity(entity)
                        .insert((AuthorizedClient, ClientSeat(seat_id)));
                    state.seats_authorized = state.seats_authorized.saturating_add(1);
                } else {
                    state.invalid_seat_bindings_rejected =
                        state.invalid_seat_bindings_rejected.saturating_add(1);
                }
            }
            ServerTransportEvent::ClientReconnected { seat, entity, .. } => {
                if seat < COMMANDER_SEAT_COUNT
                    && let Ok(seat_id) = SeatId::new(seat)
                {
                    commands
                        .entity(entity)
                        .insert((AuthorizedClient, ClientSeat(seat_id)));
                    state.reconnects_observed = state.reconnects_observed.saturating_add(1);
                } else {
                    state.invalid_seat_bindings_rejected =
                        state.invalid_seat_bindings_rejected.saturating_add(1);
                }
            }
            ServerTransportEvent::ClientDisconnected { .. } => {
                state.disconnects_observed = state.disconnects_observed.saturating_add(1);
            }
            ServerTransportEvent::Started { .. }
            | ServerTransportEvent::Stopped
            | ServerTransportEvent::FrameRejected { .. } => {}
        }
    }
}

/// Increments the dedicated server tick counter once per Bevy update.
pub fn tick_dedicated_server_state(mut state: ResMut<DedicatedServerRepliconState>) {
    state.tick_count = state.tick_count.saturating_add(1);
}

/// Strips accidental [`Replicated`] markers from Tier-3 [`DedicatedServerAdminSecret`] entities
/// before `ServerSystems::Send`.
pub fn audit_dedicated_tier3_admin_secrets(
    mut commands: Commands,
    mut state: ResMut<DedicatedServerRepliconState>,
    leaked: Query<Entity, (With<DedicatedServerAdminSecret>, With<Replicated>)>,
) {
    for entity in &leaked {
        commands.entity(entity).remove::<Replicated>();
        state.tier3_admin_secrets_stripped = state.tier3_admin_secrets_stripped.saturating_add(1);
    }
}

/// Re-export deny-all filter constructor for convenience by dedicated-server callers.
#[must_use]
pub const fn deny_all_visibility_filter() -> SeatVisibilityFilter {
    SeatVisibilityFilter::server_only()
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` dedicated server app.
pub fn build_dedicated_server_replicon_app(config: DedicatedServerRepliconConfig) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        DedicatedServerRepliconPlugin::new(config),
    ));
    app.finish();
    app
}
