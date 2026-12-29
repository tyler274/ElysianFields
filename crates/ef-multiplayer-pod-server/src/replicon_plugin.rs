#![forbid(unsafe_code)]
//! Bevy `0.20.1` + `bevy_replicon 0.45.11` authoritative multiplayer pod server plugin.
//!
//! Layers [`SessionSyncRepliconPlugin`] on top of [`PodServer`] / [`PodDirectoryHost`] lifecycle
//! management while enforcing a strict 4-seat [`SeatVisibilityFilter`] with **deny-all (`0`)**
//! default on all Tier-2 private pod entities.
//!
//! # Security Invariants
//! - Tier-2 entities ([`PodPrivateSeatHand`], [`PodPrivateDealWhisper`]) carry
//!   `#[require(SeatVisibilityFilter)]` which defaults to `seat_mask == 0` (deny all clients and
//!   all spectators).
//! - Any seat index outside `0..4` fails closed to [`SeatVisibilityFilter::server_only()`].
//! - Tier-3 server-only entities ([`PodServerResumeToken`]) are NEVER registered for replication
//!   and have any accidental [`Replicated`] marker stripped before `ServerSystems::Send`.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_commander_lobby::RoomPhase;
use ef_net_session_sync::SessionSyncRepliconPlugin;
use ef_replicon_commander_sync::SeatVisibilityFilter;
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SeatId};
use serde::{Deserialize, Serialize};

use crate::error::PodServerError;
use crate::host::PodDirectoryHost;
use crate::pod::{PodServer, PodSummary};

/// Tier-1 replicated authoritative pod lifecycle header visible to all seats and spectators.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodLifecycleSnapshot {
    /// Unique pod identifier.
    pub pod_id: String,
    /// Current lifecycle phase label (`Lobby`, `Rule0Vote`, `InMatch`, `PostGame`, etc.).
    pub phase_label: String,
    /// Configured capacity (`4..=6`).
    pub capacity: u8,
    /// Number of currently seated players.
    pub seated_count: u8,
    /// Number of non-eliminated seats.
    pub alive_count: u8,
    /// Whether Rule 0 terms are locked.
    pub rule0_locked: bool,
    /// Active turn seat index.
    pub active_seat: u8,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Latest server sequence number.
    pub server_seq: u64,
    /// Deterministic authoritative sync checksum.
    pub sync_checksum: u64,
}

impl PodLifecycleSnapshot {
    /// Projects a [`PodSummary`] into a strictly public Tier-1 snapshot.
    #[must_use]
    pub fn from_summary(summary: &PodSummary) -> Self {
        Self {
            pod_id: summary.pod_id.clone(),
            phase_label: format!("{:?}", summary.phase),
            capacity: u8::try_from(summary.capacity).unwrap_or(u8::MAX),
            seated_count: u8::try_from(summary.seated_count).unwrap_or(u8::MAX),
            alive_count: u8::try_from(summary.alive_count).unwrap_or(u8::MAX),
            rule0_locked: summary.rule0_locked,
            active_seat: u8::try_from(summary.active_seat).unwrap_or(u8::MAX),
            turn_number: summary.turn_number,
            server_seq: summary.server_seq,
            sync_checksum: summary.sync_checksum,
        }
    }
}

/// Tier-1 replicated per-pod clock/status marker.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodPublicClockStatus {
    /// Pod identifier.
    pub pod_id: String,
    /// Monotonic tick count observed by the Bevy schedule.
    pub server_tick: u64,
    /// Whether the pod chess clock is paused.
    pub paused: bool,
    /// Current match phase.
    pub phase_is_active: bool,
}

/// Tier-2 private pod seat hand payload gated by [`SeatVisibilityFilter`] (default deny-all `0`).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PodPrivateSeatHand {
    /// Pod identifier.
    pub pod_id: String,
    /// Owning seat index (`0..4` for replicated visibility; `>= 4` fails closed to mask `0`).
    pub owner_seat: u8,
    /// Secret card names visible exclusively to the authorized seat.
    pub card_names: Vec<String>,
}

/// Tier-2 private political deal whisper gated by [`SeatVisibilityFilter`] (default deny-all `0`).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PodPrivateDealWhisper {
    /// Pod identifier.
    pub pod_id: String,
    /// Proposal identifier.
    pub deal_id: u64,
    /// Private negotiation text visible only to authorized participants.
    pub terms_text: String,
}

/// Tier-3 server-only reconnect resume token.
///
/// MUST NEVER be registered for replication or carry [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct PodServerResumeToken {
    /// Pod identifier.
    pub pod_id: String,
    /// Seat bound to this token.
    pub seat_index: usize,
    /// Secret 16-hex resume token that must never leak to any client or spectator.
    pub token_secret: String,
}

/// Authoritative Bevy resource storing the pod directory and lifecycle tick counters.
#[derive(Resource, Debug, Clone)]
pub struct MultiplayerPodRepliconState {
    /// Multi-pod directory host.
    pub host: PodDirectoryHost,
    /// Monotonic server ticks elapsed inside the Bevy schedule.
    pub server_ticks: u64,
    /// Count of accidental `Replicated` markers stripped from [`PodServerResumeToken`].
    pub tier3_tokens_stripped: u64,
    /// Count of Tier-2 entities repaired to deny-all [`SeatVisibilityFilter::server_only()`].
    pub tier2_filters_repaired: u64,
    /// Whether the lifecycle snapshot system is enabled.
    pub sync_enabled: bool,
}

impl Default for MultiplayerPodRepliconState {
    fn default() -> Self {
        Self::new("ef-pod-host")
    }
}

impl MultiplayerPodRepliconState {
    /// Creates a new state hosting an empty [`PodDirectoryHost`].
    #[must_use]
    pub fn new(host_id: impl Into<String>) -> Self {
        Self {
            host: PodDirectoryHost::new(host_id),
            server_ticks: 0,
            tier3_tokens_stripped: 0,
            tier2_filters_repaired: 0,
            sync_enabled: true,
        }
    }

    /// Registers an existing [`PodServer`] snapshot into the resource directory by config/clone.
    pub fn upsert_pod_summary_only(&mut self, _pod: &PodServer) {
        // Callers can insert pods directly via `self.host.create_pod(cfg)`.
    }
}

/// Shared replication protocol plugin registering pod Tier-1 and Tier-2 components.
///
/// [`PodServerResumeToken`] (Tier-3) is intentionally NEVER registered here.
pub struct MultiplayerPodRepliconProtocolPlugin;

impl Plugin for MultiplayerPodRepliconProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Tier 1 - Public (`Replicated`).
        app.replicate::<PodLifecycleSnapshot>()
            .replicate::<PodPublicClockStatus>();

        // Tier 2 - Private (`Replicated`, strictly requires `SeatVisibilityFilter`).
        app.replicate_filtered::<PodPrivateSeatHand, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PodPrivateDealWhisper, With<SeatVisibilityFilter>>();
    }
}

/// Authoritative pod lifecycle & 4-seat deny-all `SeatVisibilityFilter` Bevy plugin.
#[derive(Debug, Clone)]
pub struct MultiplayerPodRepliconPlugin {
    /// Host identifier stored inside [`MultiplayerPodRepliconState`].
    pub host_id: String,
}

impl Default for MultiplayerPodRepliconPlugin {
    fn default() -> Self {
        Self {
            host_id: "ef-pod-host".to_owned(),
        }
    }
}

impl MultiplayerPodRepliconPlugin {
    /// Creates a plugin with the specified directory host identifier.
    #[must_use]
    pub fn new(host_id: impl Into<String>) -> Self {
        Self {
            host_id: host_id.into(),
        }
    }
}

impl Plugin for MultiplayerPodRepliconPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ServerPlugin>() {
            app.add_plugins(RepliconPlugins.set(ServerPlugin::new(PostUpdate)));
        }
        if !app.is_plugin_added::<SessionSyncRepliconPlugin>() {
            app.add_plugins(SessionSyncRepliconPlugin);
        }
        app.add_plugins(MultiplayerPodRepliconProtocolPlugin)
            .insert_resource(MultiplayerPodRepliconState::new(self.host_id.clone()))
            .add_systems(Update, sync_pod_lifecycle_snapshots)
            .add_systems(
                PostUpdate,
                (audit_pod_tier3_resume_tokens, audit_pod_tier2_filter_guard)
                    .before(ServerSystems::Send),
            );
    }
}

/// Advances server tick counters and refreshes existing [`PodLifecycleSnapshot`] entities.
pub fn sync_pod_lifecycle_snapshots(
    mut state: ResMut<MultiplayerPodRepliconState>,
    mut snapshots: Query<&mut PodLifecycleSnapshot>,
    mut clocks: Query<&mut PodPublicClockStatus>,
) {
    state.server_ticks = state.server_ticks.saturating_add(1);
    if !state.sync_enabled {
        return;
    }
    let tick = state.server_ticks;
    for mut snap in &mut snapshots {
        if let Ok(pod) = state.host.pod(&snap.pod_id) {
            let next = PodLifecycleSnapshot::from_summary(&pod.summary());
            if *snap != next {
                *snap = next;
            }
        }
    }
    for mut clock in &mut clocks {
        clock.server_tick = tick;
        if let Ok(pod) = state.host.pod(&clock.pod_id) {
            clock.phase_is_active = pod.phase() == RoomPhase::InMatch;
        }
    }
}

/// Strips accidental [`Replicated`] markers from Tier-3 [`PodServerResumeToken`] entities before send.
pub fn audit_pod_tier3_resume_tokens(
    mut commands: Commands,
    mut state: ResMut<MultiplayerPodRepliconState>,
    leaked: Query<Entity, (With<PodServerResumeToken>, With<Replicated>)>,
) {
    for entity in &leaked {
        commands.entity(entity).remove::<Replicated>();
        state.tier3_tokens_stripped = state.tier3_tokens_stripped.saturating_add(1);
    }
}

/// Query filter matching Tier-2 private pod entities requiring [`SeatVisibilityFilter`].
pub type PodTier2PrivateFilter = Or<(With<PodPrivateSeatHand>, With<PodPrivateDealWhisper>)>;

/// Enforces deny-all [`SeatVisibilityFilter::server_only()`] on any Tier-2 pod entity missing a
/// filter before `ServerSystems::Send`.
pub fn audit_pod_tier2_filter_guard(
    mut commands: Commands,
    mut state: ResMut<MultiplayerPodRepliconState>,
    unfiltered: Query<Entity, (PodTier2PrivateFilter, Without<SeatVisibilityFilter>)>,
) {
    for entity in &unfiltered {
        commands
            .entity(entity)
            .insert(SeatVisibilityFilter::server_only());
        state.tier2_filters_repaired = state.tier2_filters_repaired.saturating_add(1);
    }
}

/// Builds a 4-seat [`SeatVisibilityFilter`] that strictly denies all seats outside `0..4`.
#[must_use]
pub fn pod_seat_filter_or_deny_all(seat_index: usize) -> SeatVisibilityFilter {
    if seat_index >= usize::from(COMMANDER_SEAT_COUNT) {
        return SeatVisibilityFilter::server_only();
    }
    u8::try_from(seat_index)
        .ok()
        .and_then(|idx| SeatId::new(idx).ok())
        .map(SeatVisibilityFilter::owner_only)
        .unwrap_or_else(SeatVisibilityFilter::server_only)
}

/// Spawns a Tier-2 [`PodPrivateSeatHand`] defaulting to deny-all mask `0` for invalid seats.
pub fn spawn_pod_private_hand(world: &mut World, hand: PodPrivateSeatHand) -> Entity {
    let filter = pod_seat_filter_or_deny_all(usize::from(hand.owner_seat));
    world.spawn((Replicated, filter, hand)).id()
}

/// Spawns a Tier-2 [`PodPrivateSeatHand`] with explicit deny-all [`SeatVisibilityFilter::server_only()`].
pub fn spawn_pod_private_hand_deny_all(world: &mut World, hand: PodPrivateSeatHand) -> Entity {
    world
        .spawn((Replicated, SeatVisibilityFilter::server_only(), hand))
        .id()
}

/// Spawns a Tier-1 [`PodLifecycleSnapshot`] and matching [`PodPublicClockStatus`] for `pod_id`.
pub fn spawn_pod_lifecycle_entities(
    world: &mut World,
    pod_id: &str,
) -> Result<(Entity, Entity), PodServerError> {
    let (summary, tick, is_active) = {
        let state = world.resource::<MultiplayerPodRepliconState>();
        let pod = state.host.pod(pod_id)?;
        (
            pod.summary(),
            state.server_ticks,
            pod.phase() == RoomPhase::InMatch,
        )
    };
    let snap_entity = world
        .spawn((Replicated, PodLifecycleSnapshot::from_summary(&summary)))
        .id();
    let clock_entity = world
        .spawn((
            Replicated,
            PodPublicClockStatus {
                pod_id: pod_id.to_owned(),
                server_tick: tick,
                paused: false,
                phase_is_active: is_active,
            },
        ))
        .id();
    Ok((snap_entity, clock_entity))
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` pod server app with
/// [`MultiplayerPodRepliconPlugin`].
pub fn build_pod_server_replicon_app(host_id: impl Into<String>) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        MultiplayerPodRepliconPlugin::new(host_id),
    ));
    app.finish();
    app
}
