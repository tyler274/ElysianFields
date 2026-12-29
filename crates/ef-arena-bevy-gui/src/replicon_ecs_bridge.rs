//! Desktop Bevy `0.20.1` bridge mounting [`TabletopEcsPlugin`] (`ef-bevy-ecs-tabletop`)
//! alongside authoritative `bevy_replicon 0.45.11` server/client builders uniting
//! `ef-replicon-transport` and `ef-replicon-commander-sync`.
//!
//! Crate-level `#![forbid(unsafe_code)]` is enforced in `src/lib.rs`.

use std::net::SocketAddr;
use std::time::Duration;

use avian3d::PhysicsPlugins;
use avian3d::prelude::Gravity;
use bevy::MinimalPlugins;
use bevy::app::{App, Plugin, PluginGroup, PostUpdate};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::state::app::StatesPlugin;
use bevy::state::state::State;
use bevy::transform::TransformPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_bevy_ecs_tabletop::{
    CardEntityIndex, TabletopEcsPlugin, TabletopScreenState, TurnStepState, ecs_snapshot_digest,
    ingest_redacted_snapshot,
};
use ef_replicon_commander_sync::{
    CommanderRepliconProtocolPlugin, CommanderRepliconSyncPlugin, SecurityAuditLog,
};
use ef_replicon_transport::{
    AuthPolicy, EfRepliconTcpClientPlugin, EfRepliconTcpServerPlugin, TcpClientConfig,
    TcpClientHandle, TcpServerConfig, TcpServerHandle,
};
use serde::{Deserialize, Serialize};

use crate::error::ArenaGuiError;
use crate::plugin::ArenaGuiSessionResource;

/// Operating mode of the Replicon networking bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepliconNetworkMode {
    /// Local solo play with synchronized ECS tabletop only.
    #[default]
    Offline,
    /// Headless or embedded authoritative `bevy_replicon` pod server.
    AuthoritativeServer,
    /// Connected `bevy_replicon` client bound to an authoritative server.
    ConnectedClient,
}

/// Maximum seated player count permitted in a Commander Replicon pod (`0..4`).
pub const MAX_REPLICON_SEATS: u8 = 4;

/// Live Bevy `Resource` summarizing synchronized ECS tabletop and Replicon security state.
#[allow(clippy::struct_excessive_bools)]
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepliconNetworkStatus {
    /// Current networking mode.
    pub mode: RepliconNetworkMode,
    /// True once [`TabletopEcsPlugin`] is mounted into the `App`.
    pub ecs_tabletop_mounted: bool,
    /// Number of [`ef_commander_live_session::RedactedTableSnapshot`] ingestions synced into ECS.
    pub ecs_synced_snapshots: u64,
    /// Number of canonical card entities currently indexed in [`CardEntityIndex`].
    pub ecs_card_count: usize,
    /// Latest [`TabletopScreenState`] label mirrored in the ECS world.
    pub ecs_screen_state: String,
    /// Latest [`TurnStepState`] label mirrored in the ECS world.
    pub ecs_turn_step: String,
    /// Deterministic FNV-1a 64-bit digest of the latest ECS tabletop snapshot.
    pub ecs_last_digest: u64,
    /// Local bind address (server) or peer address (client), if configured.
    pub bind_or_peer_addr: Option<String>,
    /// True when `SeatVisibilityFilter` (default deny-all) enforcement is active.
    pub visibility_filter_active: bool,
    /// True when Tier-3 server-only isolation auditing is active.
    pub tier3_isolation_active: bool,
    /// Assigned seat index for connected clients, if authenticated.
    pub assigned_seat: Option<u8>,
    /// Count of security violations recorded by [`SecurityAuditLog`] on authoritative servers.
    pub security_violations: usize,
    /// Most recent transport or bridge error message, if any.
    pub last_error: Option<String>,
    /// Monotonic `ArenaGuiSessionResource::ui_revision` last synced into ECS.
    last_synced_revision: u64,
}

impl Default for RepliconNetworkStatus {
    fn default() -> Self {
        Self {
            mode: RepliconNetworkMode::Offline,
            ecs_tabletop_mounted: false,
            ecs_synced_snapshots: 0,
            ecs_card_count: 0,
            ecs_screen_state: TabletopScreenState::default().label().to_owned(),
            ecs_turn_step: TurnStepState::default().label().to_owned(),
            ecs_last_digest: 0,
            bind_or_peer_addr: None,
            visibility_filter_active: true,
            tier3_isolation_active: true,
            assigned_seat: None,
            security_violations: 0,
            last_error: None,
            last_synced_revision: 0,
        }
    }
}

impl RepliconNetworkStatus {
    /// Returns the highest monotonic `ArenaGuiSessionResource::ui_revision` synced into ECS.
    #[must_use]
    pub const fn last_synced_revision(&self) -> u64 {
        self.last_synced_revision
    }

    /// Resets transient network and session state on disconnect while keeping
    /// fail-closed `visibility_filter_active` and `tier3_isolation_active` enabled
    /// and preserving `ecs_tabletop_mounted`.
    pub fn reset_for_disconnect(&mut self) {
        self.mode = RepliconNetworkMode::Offline;
        self.ecs_synced_snapshots = 0;
        self.ecs_card_count = 0;
        self.ecs_screen_state = TabletopScreenState::default().label().to_owned();
        self.ecs_turn_step = TurnStepState::default().label().to_owned();
        self.ecs_last_digest = 0;
        self.bind_or_peer_addr = None;
        self.visibility_filter_active = true;
        self.tier3_isolation_active = true;
        self.assigned_seat = None;
        self.security_violations = 0;
        self.last_error = None;
        self.last_synced_revision = 0;
    }
}

/// Bevy plugin mounting [`TabletopEcsPlugin`] (with `TransformPlugin` and `avian3d`
/// `PhysicsPlugins`) and [`RepliconNetworkStatus`] inside `ArenaBevyGuiPlugin`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RepliconEcsBridgePlugin;

impl Plugin for RepliconEcsBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TransformPlugin>() {
            app.add_plugins(TransformPlugin);
        }
        if !app.world().contains_resource::<Gravity>() {
            app.add_plugins(PhysicsPlugins::default());
        }
        if !app.is_plugin_added::<TabletopEcsPlugin>() {
            app.add_plugins(TabletopEcsPlugin);
        }
        app.insert_resource(RepliconNetworkStatus {
            mode: RepliconNetworkMode::Offline,
            ecs_tabletop_mounted: true,
            ecs_screen_state: TabletopScreenState::default().label().to_owned(),
            ecs_turn_step: TurnStepState::default().label().to_owned(),
            visibility_filter_active: true,
            tier3_isolation_active: true,
            ..Default::default()
        });
    }
}

/// Exclusive `Update` system keeping the [`TabletopEcsPlugin`] world synchronized with
/// [`ArenaGuiSessionResource::last_snapshot`] whenever a new snapshot or revision arrives.
pub fn sync_arena_snapshot_to_ecs_tabletop(world: &mut World) {
    let (ui_revision, already_synced, snapshot) = {
        let Some(session) = world.get_resource::<ArenaGuiSessionResource>() else {
            return;
        };
        let status = world.get_resource::<RepliconNetworkStatus>();
        let already = status.is_some_and(|s| {
            session.ui_revision < s.last_synced_revision
                || (session.ui_revision == s.last_synced_revision
                    && (s.ecs_synced_snapshots > 0 || session.last_snapshot.is_none()))
        });
        (
            session.ui_revision,
            already,
            if already {
                None
            } else {
                session.last_snapshot.clone()
            },
        )
    };

    if already_synced {
        return;
    }

    if let Some(snap) = snapshot.as_ref() {
        ingest_redacted_snapshot(world, snap);
    }

    let card_count = world
        .get_resource::<CardEntityIndex>()
        .map_or(0, |idx| idx.by_object_id.len());
    let screen_label = world
        .get_resource::<State<TabletopScreenState>>()
        .map_or_else(
            || TabletopScreenState::default().label().to_owned(),
            |s| s.get().label().to_owned(),
        );
    let step_label = world.get_resource::<State<TurnStepState>>().map_or_else(
        || TurnStepState::default().label().to_owned(),
        |s| s.get().label().to_owned(),
    );
    let digest = if snapshot.is_some() {
        ecs_snapshot_digest(world)
    } else {
        world
            .get_resource::<RepliconNetworkStatus>()
            .map_or(0, |s| s.ecs_last_digest)
    };

    if let Some(mut status) = world.get_resource_mut::<RepliconNetworkStatus>() {
        status.ecs_tabletop_mounted = true;
        if snapshot.is_some() {
            status.ecs_synced_snapshots = status.ecs_synced_snapshots.saturating_add(1);
            status.ecs_last_digest = digest;
        }
        status.ecs_card_count = card_count;
        status.ecs_screen_state = screen_label;
        status.ecs_turn_step = step_label;
        status.last_synced_revision = ui_revision;
    }
}

/// Builds a headless authoritative `bevy_replicon 0.45.11` server `App` combining
/// [`CommanderRepliconSyncPlugin`] (`SeatVisibilityFilter` zero-leak enforcement +
/// Tier-3 isolation guards + `FromClient<CommanderNetAction>` validator) with
/// [`EfRepliconTcpServerPlugin`] bound to `bind_addr`.
pub fn build_replicon_authoritative_server_app(
    bind_addr: SocketAddr,
) -> Result<App, ArenaGuiError> {
    build_replicon_authoritative_server_app_with_config(TcpServerConfig::new(bind_addr))
}

/// Builds a headless authoritative `bevy_replicon 0.45.11` server `App` using an explicit
/// [`TcpServerConfig`].
pub fn build_replicon_authoritative_server_app_with_config(
    config: TcpServerConfig,
) -> Result<App, ArenaGuiError> {
    config
        .validate()
        .map_err(|err| ArenaGuiError::InvalidConfig(format!("invalid replicon config: {err}")))?;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        CommanderRepliconSyncPlugin,
        EfRepliconTcpServerPlugin::with_config(config),
    ))
    .add_plugins((
        ef_commander_dedicated_server::DedicatedServerRepliconPlugin::new(
            ef_commander_dedicated_server::DedicatedServerRepliconConfig::headless(),
        ),
        ef_net_session_sync::SessionSyncRepliconPlugin,
        ef_multiplayer_pod_server::MultiplayerPodRepliconPlugin::new("pod-server"),
        ef_net_commander::CommanderNetPlugin,
        ef_ws_multiplayer_gateway::WsGatewayRepliconPlugin::new(
            ef_ws_multiplayer_gateway::WsGatewayRepliconConfig::default(),
        ),
        // Converged G85 Replicon networking/broadcast/chat plugins:
        ef_net_transport::NetTransportRepliconBevyPlugin::default(),
        ef_spectator_broadcast_ui::SpectatorBroadcastBevyPlugin,
        ef_table_chat_whispers::TableChatWhispersBevyPlugin,
    ));
    app.finish();
    app.cleanup();

    if let Some(err) = app.world().resource::<TcpServerHandle>().last_bind_error() {
        return Err(ArenaGuiError::InvalidConfig(format!(
            "failed to bind replicon server: {err}"
        )));
    }

    let bound_addr = app
        .world()
        .resource::<TcpServerHandle>()
        .local_addr()
        .map(|addr| addr.to_string());
    let violation_count = app
        .world()
        .get_resource::<SecurityAuditLog>()
        .map_or(0, SecurityAuditLog::len);

    app.insert_resource(RepliconNetworkStatus {
        mode: RepliconNetworkMode::AuthoritativeServer,
        ecs_tabletop_mounted: false,
        bind_or_peer_addr: bound_addr,
        visibility_filter_active: true,
        tier3_isolation_active: true,
        security_violations: violation_count,
        ..Default::default()
    });

    Ok(app)
}

/// Builds a headless `bevy_replicon 0.45.11` client `App` with matching
/// [`CommanderRepliconProtocolPlugin`] and initiates an `EFNT`-framed TCP handshake
/// to `server_addr`.
pub fn connect_replicon_client_app(
    server_addr: SocketAddr,
    token: impl Into<String>,
    requested_seat: Option<u8>,
    client_label: impl Into<String>,
) -> Result<App, ArenaGuiError> {
    if let Some(seat) = requested_seat
        && seat >= MAX_REPLICON_SEATS
    {
        return Err(ArenaGuiError::InvalidConfig(format!(
            "requested seat {seat} exceeds max seat index {}",
            MAX_REPLICON_SEATS - 1
        )));
    }

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        CommanderRepliconProtocolPlugin,
        EfRepliconTcpClientPlugin::new(),
    ));
    app.insert_resource(RepliconNetworkStatus {
        mode: RepliconNetworkMode::ConnectedClient,
        ecs_tabletop_mounted: false,
        bind_or_peer_addr: Some(server_addr.to_string()),
        visibility_filter_active: true,
        tier3_isolation_active: true,
        assigned_seat: requested_seat,
        ..Default::default()
    });
    app.finish();
    app.cleanup();

    app.world_mut()
        .resource_mut::<TcpClientHandle>()
        .connect(
            TcpClientConfig::new(server_addr),
            token,
            requested_seat,
            client_label,
        )
        .map_err(|err| ArenaGuiError::CommandRejected(format!("replicon connect failed: {err}")))?;

    Ok(app)
}

/// Runs a headless authoritative `bevy_replicon 0.45.11` Commander pod server bound to
/// `bind_addr` with `AuthPolicy::OpenUnique`, `EFNT` TCP framing, constant-time token
/// auth, and zero-leak `SeatVisibilityFilter` enforcement.
pub fn run_headless_replicon_pod_server(bind_addr: &str, seats: u8) -> Result<(), ArenaGuiError> {
    run_headless_replicon_pod_server_with_policy(bind_addr, seats, AuthPolicy::OpenUnique)
}

/// Runs a headless authoritative `bevy_replicon 0.45.11` Commander pod server bound to
/// `bind_addr` with an explicit [`AuthPolicy`].
pub fn run_headless_replicon_pod_server_with_policy(
    bind_addr: &str,
    seats: u8,
    auth_policy: AuthPolicy,
) -> Result<(), ArenaGuiError> {
    let addr: SocketAddr = bind_addr
        .parse()
        .map_err(|err| ArenaGuiError::InvalidConfig(format!("invalid bind address: {err}")))?;
    let mut config = TcpServerConfig::new(addr);
    config.max_seats = seats.clamp(1, MAX_REPLICON_SEATS);
    config.auth_policy = auth_policy;

    let mut app = build_replicon_authoritative_server_app_with_config(config)?;
    let bound = app
        .world()
        .resource::<TcpServerHandle>()
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|| bind_addr.to_owned());

    println!(
        "ef-game-app: serving authoritative bevy_replicon 0.45.11 Commander pod on {bound} (max_seats={}, visibility_filter=deny_all_default)",
        seats.clamp(1, MAX_REPLICON_SEATS)
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());

    loop {
        app.update();
        if let Some(audit) = app.world().get_resource::<SecurityAuditLog>() {
            let violations = audit.len();
            if let Some(mut status) = app.world_mut().get_resource_mut::<RepliconNetworkStatus>() {
                status.security_violations = violations;
            }
        }
        if app
            .world()
            .resource::<TcpServerHandle>()
            .local_addr()
            .is_none()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    app.world_mut().resource_mut::<TcpServerHandle>().stop();
    Ok(())
}
