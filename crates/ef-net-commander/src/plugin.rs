//! Bevy `0.20.1` and `bevy_replicon 0.45.11` headless server plugin and app builder.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;

use crate::protocol::{CommanderNetCommand, PublicTableState};
use crate::server::AuthoritativeServerState;

/// Marker component identifying the replicated singleton entity carrying [`PublicTableState`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PublicTableEntity;

/// Registers shared replication rules and client message definitions identically on server and client.
pub fn register_shared_protocol(app: &mut App) {
    app.replicate::<PublicTableState>()
        .add_client_message::<CommanderNetCommand>(Channel::Ordered);
}

/// Bevy plugin registering `bevy_replicon` rules and public table state synchronization.
#[derive(Debug, Default)]
pub struct CommanderNetPlugin;

impl Plugin for CommanderNetPlugin {
    fn build(&self, app: &mut App) {
        register_shared_protocol(app);
        app.add_systems(Startup, spawn_public_table_state)
            .add_systems(Update, sync_public_table_state);
    }
}

/// Spawns the replicated [`PublicTableState`] entity if [`AuthoritativeServerState`] is present.
pub fn spawn_public_table_state(
    mut commands: Commands,
    server_state: Option<Res<AuthoritativeServerState>>,
    existing: Query<Entity, With<PublicTableEntity>>,
) {
    let Some(server_state) = server_state else {
        return;
    };
    if !existing.is_empty() {
        return;
    }
    commands.spawn((
        PublicTableEntity,
        Replicated,
        server_state.build_public_table_state(),
    ));
}

/// Updates the replicated [`PublicTableState`] whenever [`AuthoritativeServerState`] changes.
pub fn sync_public_table_state(
    server_state: Option<Res<AuthoritativeServerState>>,
    mut query: Query<&mut PublicTableState, With<PublicTableEntity>>,
) {
    let Some(server_state) = server_state else {
        return;
    };
    if !server_state.is_changed() {
        return;
    }
    let next_state = server_state.build_public_table_state();
    for mut current_state in &mut query {
        if *current_state != next_state {
            *current_state = next_state.clone();
        }
    }
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` authoritative server app.
pub fn build_headless_net_app(server_state: AuthoritativeServerState) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        CommanderNetPlugin,
    ))
    .insert_resource(server_state)
    .finish();
    app
}
