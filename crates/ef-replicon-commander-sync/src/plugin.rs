#![forbid(unsafe_code)]
//! Bevy + `bevy_replicon 0.45.11` plugins and headless server/client builders.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_table_chat_whispers::SeatId;

use crate::tiers::{
    ClientSeat, PrivateAllianceWhisper, PrivateFaceDownSecret, PrivateHandCard, PrivateScryBuffer,
    PublicBattlefieldPermanent, PublicCardBackCount, PublicExileEntry, PublicGraveyardEntry,
    PublicSeatSummary, PublicStackEntry, PublicTurnPhase, SeatVisibilityFilter, SpectatorClient,
    SpectatorDelayBuffer,
};
use crate::validation::{
    CommanderNetAction, NetMessageFirewall, SecurityAuditLog, TurnAuthorityState,
    ValidatedActionQueue, audit_tier2_filter_guard, audit_tier3_isolation, validate_client_action,
};

/// Shared replication protocol plugin registered on both server and client `App`s so
/// `bevy_replicon`'s `ProtocolHasher` matches identically.
///
/// Tier-3 components (`AuthoritativeLibraryDeck`, `HiddenRngSeed`, `ReconnectSecretToken`)
/// are intentionally NEVER registered here.
pub struct CommanderRepliconProtocolPlugin;

impl Plugin for CommanderRepliconProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Tier 1 - Public (`Replicated`, visible to all seats + spectators).
        app.replicate::<PublicBattlefieldPermanent>()
            .replicate::<PublicStackEntry>()
            .replicate::<PublicSeatSummary>()
            .replicate::<PublicTurnPhase>()
            .replicate::<PublicGraveyardEntry>()
            .replicate::<PublicExileEntry>()
            .replicate::<PublicCardBackCount>();

        // Tier 2 - Private (`Replicated`, strictly requires `SeatVisibilityFilter`).
        app.replicate_filtered::<PrivateHandCard, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateScryBuffer, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateFaceDownSecret, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateAllianceWhisper, With<SeatVisibilityFilter>>();

        // Ordered client-to-server action event.
        app.add_client_event::<CommanderNetAction>(Channel::Ordered);
    }
}

/// Server-side security & visibility enforcement plugin layered on top of
/// [`CommanderRepliconProtocolPlugin`].
pub struct CommanderRepliconSyncPlugin;

impl Plugin for CommanderRepliconSyncPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(CommanderRepliconProtocolPlugin)
            .add_visibility_filter::<SeatVisibilityFilter>()
            .init_resource::<TurnAuthorityState>()
            .init_resource::<SecurityAuditLog>()
            .init_resource::<ValidatedActionQueue>()
            .init_resource::<NetMessageFirewall>()
            .init_resource::<SpectatorDelayBuffer>()
            .add_observer(validate_client_action)
            .add_systems(
                PostUpdate,
                (audit_tier3_isolation, audit_tier2_filter_guard).before(ServerSystems::Send),
            );
    }
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` authoritative server app.
pub fn build_sync_server_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        CommanderRepliconSyncPlugin,
    ));
    app.finish();
    app
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` client app with matching protocol.
pub fn build_sync_client_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        CommanderRepliconProtocolPlugin,
    ));
    app.finish();
    app
}

/// Starts the server, spawns a `ConnectedClient` bound to `seat`, and completes the handshake.
pub fn connect_and_authorize_seat(server_app: &mut App, seat: SeatId) -> Entity {
    server_app
        .world_mut()
        .resource_mut::<NextState<ServerState>>()
        .as_mut()
        .set_if_different(ServerState::Running);
    server_app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            ClientSeat(seat),
        ))
        .id()
}

/// Starts the server and spawns a read-only `SpectatorClient` with NO [`ClientSeat`].
pub fn connect_and_authorize_spectator(server_app: &mut App) -> Entity {
    server_app
        .world_mut()
        .resource_mut::<NextState<ServerState>>()
        .as_mut()
        .set_if_different(ServerState::Running);
    server_app
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id()
}
