#![forbid(unsafe_code)]
//! Bevy `0.20.1` + `bevy_replicon 0.45.11` plugin bridging [`AuthoritativeSyncCoordinator`]
//! into the 3-tier Commander replication security model.
//!
//! # Security Tiers
//! - **Tier 1 (Public, `Replicated`)**: [`SessionSyncPublicHeader`], [`SessionSyncPublicSeat`],
//!   and [`SessionSyncCardBackCount`]. Visible to all connected seats and delayed spectators.
//! - **Tier 2 (Private, `Replicated` + `#[require(SeatVisibilityFilter)]`)**:
//!   [`SessionSyncPrivateHand`] and [`SessionSyncPrivateFaceDown`]. Defaults to deny-all mask `0`
//!   and registered strictly with `replicate_filtered::<T, With<SeatVisibilityFilter>>()`.
//! - **Tier 3 (Server-Only Secrets)**: [`SessionSyncServerLibrary`] and
//!   [`SessionSyncServerSecretToken`]. Never registered for replication and actively stripped if
//!   `Replicated` is accidentally attached before `ServerSystems::Send`.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_replicon_commander_sync::{CommanderRepliconSyncPlugin, SeatVisibilityFilter};
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SeatId};
use serde::{Deserialize, Serialize};

use crate::coordinator::AuthoritativeSyncCoordinator;
use crate::protocol::{SeatZoneState, SyncError};

/// Tier-1 replicated header summarizing the authoritative session sync stream.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSyncPublicHeader {
    /// Logical room identifier.
    pub room_id: String,
    /// Monotonic server sequence number.
    pub current_seq: u64,
    /// Authoritative simulation tick.
    pub current_tick: u64,
    /// Deterministic FNV-1a checksum of authoritative state.
    pub authoritative_checksum: u64,
    /// Total seated players in the session.
    pub seat_count: u8,
    /// Spectator broadcast delay in ticks.
    pub spectator_delay_ticks: u32,
}

/// Tier-1 replicated public zone summary for a single seat.
///
/// Never contains hand contents, library order, or face-down exile identities.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSyncPublicSeat {
    /// Zero-based seat index.
    pub seat_index: u8,
    /// Public display name.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Commander tax counter.
    pub commander_tax: u32,
    /// Public battlefield card names.
    pub battlefield: Vec<String>,
    /// Public graveyard card names.
    pub graveyard: Vec<String>,
    /// Public face-up exile card names.
    pub exile_face_up: Vec<String>,
    /// Public command-zone card names.
    pub command_zone: Vec<String>,
    /// Public stack entries.
    pub stack: Vec<String>,
}

/// Tier-1 replicated opaque card-back counts for a seat's hidden zones.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSyncCardBackCount {
    /// Zero-based seat index.
    pub seat_index: u8,
    /// Hidden hand cardinality.
    pub hand_count: u32,
    /// Hidden library cardinality.
    pub library_count: u32,
    /// Hidden face-down exile cardinality.
    pub exile_face_down_count: u32,
}

/// Tier-2 private hand contents gated strictly by [`SeatVisibilityFilter`] (default deny-all `0`).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct SessionSyncPrivateHand {
    /// Owning seat index.
    pub owner_seat: u8,
    /// Private card names visible exclusively to `owner_seat`.
    pub cards: Vec<String>,
    /// Sequence number at which this private snapshot was captured.
    pub seq: u64,
}

/// Tier-2 private face-down exile contents gated strictly by [`SeatVisibilityFilter`] (default deny-all `0`).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct SessionSyncPrivateFaceDown {
    /// Owning seat index.
    pub owner_seat: u8,
    /// Hidden card names visible strictly to authorized seats (deny-all by default).
    pub cards: Vec<String>,
    /// Sequence number at which this private snapshot was captured.
    pub seq: u64,
}

/// Tier-3 server-only ordered library deck.
///
/// MUST NEVER be registered for replication or carry [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SessionSyncServerLibrary {
    /// Owning seat index.
    pub owner_seat: u8,
    /// Exact hidden top-to-bottom library order.
    pub ordered_cards: Vec<String>,
}

/// Tier-3 server-only secret reconnect/session token marker.
///
/// MUST NEVER be registered for replication or carry [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SessionSyncServerSecretToken {
    /// Seat index bound to this secret.
    pub owner_seat: u8,
    /// Opaque secret material that must never appear on the wire.
    pub token_secret: String,
}

/// Resource tracking Tier-3/Tier-2 guard strips triggered by [`SessionSyncRepliconPlugin`].
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SessionSyncSecurityMetrics {
    /// Number of accidental `Replicated` markers stripped from Tier-3 entities.
    pub tier3_replicated_stripped: u64,
    /// Number of Tier-2 entities detected missing `SeatVisibilityFilter` (repaired fail-closed).
    pub tier2_missing_filter_repaired: u64,
    /// Total coordinator projection passes executed.
    pub sync_passes: u64,
    /// Last projected authoritative checksum.
    pub last_projected_checksum: u64,
}

/// Optional resource holding an [`AuthoritativeSyncCoordinator`] projected into ECS by
/// [`SessionSyncRepliconPlugin`].
#[derive(Resource, Debug, Clone)]
pub struct SessionSyncCoordinatorResource(pub AuthoritativeSyncCoordinator);

/// Query filter matching Tier-3 server-only entities defined by this crate.
pub type SessionSyncTier3Filter = Or<(
    With<SessionSyncServerLibrary>,
    With<SessionSyncServerSecretToken>,
)>;

/// Query filter matching Tier-2 private entities defined by this crate.
pub type SessionSyncTier2Filter = Or<(
    With<SessionSyncPrivateHand>,
    With<SessionSyncPrivateFaceDown>,
)>;

/// Shared replication protocol plugin registering Tier-1 public and Tier-2 filtered components.
///
/// Tier-3 markers ([`SessionSyncServerLibrary`], [`SessionSyncServerSecretToken`]) are
/// intentionally NEVER registered here.
pub struct SessionSyncRepliconProtocolPlugin;

impl Plugin for SessionSyncRepliconProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Tier 1 - Public (`Replicated`, visible to all seats + delayed spectators).
        app.replicate::<SessionSyncPublicHeader>()
            .replicate::<SessionSyncPublicSeat>()
            .replicate::<SessionSyncCardBackCount>();

        // Tier 2 - Private (`Replicated`, strictly requires `SeatVisibilityFilter`).
        app.replicate_filtered::<SessionSyncPrivateHand, With<SeatVisibilityFilter>>()
            .replicate_filtered::<SessionSyncPrivateFaceDown, With<SeatVisibilityFilter>>();
    }
}

/// Bevy `0.20.1` + `bevy_replicon 0.45.11` plugin enforcing 3-tier session sync separation.
#[derive(Debug, Default)]
pub struct SessionSyncRepliconPlugin;

impl Plugin for SessionSyncRepliconPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ServerPlugin>() {
            app.add_plugins(RepliconPlugins.set(ServerPlugin::new(PostUpdate)));
        }
        if !app.is_plugin_added::<CommanderRepliconSyncPlugin>() {
            app.add_plugins(CommanderRepliconSyncPlugin);
        }
        app.add_plugins(SessionSyncRepliconProtocolPlugin)
            .init_resource::<SessionSyncSecurityMetrics>()
            .add_systems(
                PostUpdate,
                (
                    audit_session_sync_tier3_isolation,
                    audit_session_sync_tier2_filter_guard,
                )
                    .before(ServerSystems::Send),
            );
    }
}

/// Strips accidental [`Replicated`] markers from Tier-3 session-sync secret entities before send.
pub fn audit_session_sync_tier3_isolation(
    mut commands: Commands,
    mut metrics: ResMut<SessionSyncSecurityMetrics>,
    leaked: Query<Entity, (SessionSyncTier3Filter, With<Replicated>)>,
) {
    for entity in &leaked {
        commands.entity(entity).remove::<Replicated>();
        metrics.tier3_replicated_stripped = metrics.tier3_replicated_stripped.saturating_add(1);
    }
}

/// Inserts a deny-all [`SeatVisibilityFilter::server_only()`] on any Tier-2 session-sync entity
/// missing a visibility filter before send (fail-closed defense in depth).
pub fn audit_session_sync_tier2_filter_guard(
    mut commands: Commands,
    mut metrics: ResMut<SessionSyncSecurityMetrics>,
    unfiltered: Query<Entity, (SessionSyncTier2Filter, Without<SeatVisibilityFilter>)>,
) {
    for entity in &unfiltered {
        commands
            .entity(entity)
            .insert(SeatVisibilityFilter::server_only());
        metrics.tier2_missing_filter_repaired =
            metrics.tier2_missing_filter_repaired.saturating_add(1);
    }
}

/// Converts a raw zero-based seat index into a `SeatId` strictly within `0..4`.
///
/// Any seat index `>= 4` returns `None` so visibility filters fail closed (deny-all mask `0`).
#[must_use]
pub fn seat_id_checked(seat_index: usize) -> Option<SeatId> {
    if seat_index >= usize::from(COMMANDER_SEAT_COUNT) {
        return None;
    }
    let idx = u8::try_from(seat_index).ok()?;
    SeatId::new(idx).ok()
}

/// Computes the fail-closed [`SeatVisibilityFilter`] for an owner seat.
///
/// Seats `0..4` receive `owner_only(seat)`; any out-of-range seat returns `server_only()` (mask `0`).
#[must_use]
pub fn fail_closed_owner_filter(seat_index: usize) -> SeatVisibilityFilter {
    seat_id_checked(seat_index)
        .map(SeatVisibilityFilter::owner_only)
        .unwrap_or_else(SeatVisibilityFilter::server_only)
}

/// Spawns a Tier-2 [`SessionSyncPrivateHand`] gated strictly to `hand.owner_seat`
/// (or deny-all mask `0` if out of the 4-seat `SeatVisibilityFilter` domain).
pub fn spawn_session_private_hand(world: &mut World, hand: SessionSyncPrivateHand) -> Entity {
    let filter = fail_closed_owner_filter(usize::from(hand.owner_seat));
    world.spawn((Replicated, filter, hand)).id()
}

/// Spawns a Tier-2 [`SessionSyncPrivateFaceDown`] defaulting strictly to deny-all mask `0`
/// unless `owner_only` is explicitly granted within `0..4`.
pub fn spawn_session_private_face_down(
    world: &mut World,
    face_down: SessionSyncPrivateFaceDown,
    filter: SeatVisibilityFilter,
) -> Entity {
    world.spawn((Replicated, filter, face_down)).id()
}

/// Tuple of spawned `(tier1_public, tier2_private, tier3_server_only)` entity lists.
pub type ProjectedTierEntities = (Vec<Entity>, Vec<Entity>, Vec<Entity>);

/// Projects a [`SeatZoneState`] slice into Tier-1 public, Tier-2 filtered private, and Tier-3
/// server-only ECS entities inside `world`.
///
/// Face-down exile identities default to [`SeatVisibilityFilter::server_only()`] (deny-all mask `0`)
/// matching the strict redaction contract in [`crate::protocol`].
pub fn project_seat_zones_to_world(
    world: &mut World,
    seats: &[SeatZoneState],
    seq: u64,
) -> Result<ProjectedTierEntities, SyncError> {
    let mut tier1 = Vec::with_capacity(seats.len() * 2);
    let mut tier2 = Vec::with_capacity(seats.len() * 2);
    let mut tier3 = Vec::with_capacity(seats.len());

    for seat in seats {
        let seat_u8 = u8::try_from(seat.seat_index).unwrap_or(u8::MAX);
        let pub_seat = world
            .spawn((
                Replicated,
                SessionSyncPublicSeat {
                    seat_index: seat_u8,
                    display_name: seat.display_name.clone(),
                    life: seat.life,
                    commander_tax: seat.commander_tax,
                    battlefield: seat.battlefield.clone(),
                    graveyard: seat.graveyard.clone(),
                    exile_face_up: seat.exile_face_up.clone(),
                    command_zone: seat.command_zone.clone(),
                    stack: seat.stack.clone(),
                },
            ))
            .id();
        let counts = world
            .spawn((
                Replicated,
                SessionSyncCardBackCount {
                    seat_index: seat_u8,
                    hand_count: u32::try_from(seat.hand.len()).unwrap_or(u32::MAX),
                    library_count: u32::try_from(seat.library.len()).unwrap_or(u32::MAX),
                    exile_face_down_count: u32::try_from(seat.exile_face_down.len())
                        .unwrap_or(u32::MAX),
                },
            ))
            .id();
        tier1.push(pub_seat);
        tier1.push(counts);

        let hand_entity = spawn_session_private_hand(
            world,
            SessionSyncPrivateHand {
                owner_seat: seat_u8,
                cards: seat.hand.clone(),
                seq,
            },
        );
        tier2.push(hand_entity);

        if !seat.exile_face_down.is_empty() {
            // Deny-all by default: even owner does not see face-down exile identities unless authorized.
            let fd_entity = spawn_session_private_face_down(
                world,
                SessionSyncPrivateFaceDown {
                    owner_seat: seat_u8,
                    cards: seat.exile_face_down.clone(),
                    seq,
                },
                SeatVisibilityFilter::server_only(),
            );
            tier2.push(fd_entity);
        }

        // Tier-3 server-only ordered library: NEVER attach `Replicated`.
        let lib_entity = world
            .spawn(SessionSyncServerLibrary {
                owner_seat: seat_u8,
                ordered_cards: seat.library.clone(),
            })
            .id();
        tier3.push(lib_entity);
    }

    Ok((tier1, tier2, tier3))
}

/// Spawns a Tier-1 [`SessionSyncPublicHeader`] from an [`AuthoritativeSyncCoordinator`].
pub fn spawn_session_public_header(
    world: &mut World,
    coordinator: &AuthoritativeSyncCoordinator,
) -> Entity {
    let checksum = coordinator.authoritative_checksum();
    let entity = world
        .spawn((
            Replicated,
            SessionSyncPublicHeader {
                room_id: coordinator.room_id().to_owned(),
                current_seq: coordinator.current_seq(),
                current_tick: coordinator.current_tick(),
                authoritative_checksum: checksum,
                seat_count: u8::try_from(coordinator.seat_count()).unwrap_or(u8::MAX),
                spectator_delay_ticks: coordinator.spectator_delay_ticks(),
            },
        ))
        .id();
    if let Some(mut metrics) = world.get_resource_mut::<SessionSyncSecurityMetrics>() {
        metrics.sync_passes = metrics.sync_passes.saturating_add(1);
        metrics.last_projected_checksum = checksum;
    }
    entity
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` server app configured with
/// [`SessionSyncRepliconPlugin`].
pub fn build_session_sync_replicon_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SessionSyncRepliconPlugin));
    app.finish();
    app
}
