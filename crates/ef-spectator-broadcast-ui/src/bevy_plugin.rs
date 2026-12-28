//! Opt-in Bevy `0.20.1` + `bevy_replicon 0.45.11` + `bevy_feathers` plugin for
//! live tournament spectator & caster broadcast overlays with strict delay gating.

use bevy::app::{App, Plugin, PluginGroup, PostUpdate, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::state::app::StatesPlugin;
use bevy::ui::widget::Text;
use bevy::ui::{Display, FlexDirection, Node, UiRect, px};
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_commander_lobby::{DEFAULT_SPECTATOR_DELAY_TICKS, SeatZoneSnapshot};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::moments::{BroadcastClipReel, ClipBookmark};
use crate::overlay::{
    BroadcastFrame, DelayedCasterFeed, SeatBroadcastTelemetry, SpectatorOverlayMode,
};
use crate::win_prob::{WinProbHistory, WinProbInput};

/// Visibility gate attached to delayed caster-booth hand reveal replication entities.
///
/// Defaults strictly to `caster_authorized = false` (deny-all) so public spectators
/// never receive delayed hand payloads unless explicitly authorized after delay clearance.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CasterBoothVisibilityFilter {
    /// `true` iff this entity has cleared broadcast delay AND is restricted to caster booths.
    pub caster_authorized: bool,
    /// Snapshot tick that cleared the delay gate.
    pub cleared_at_tick: u64,
}

impl CasterBoothVisibilityFilter {
    /// Fail-closed deny-all filter (`caster_authorized == false`).
    #[must_use]
    pub const fn deny_all() -> Self {
        Self {
            caster_authorized: false,
            cleared_at_tick: 0,
        }
    }

    /// Marks a delayed snapshot as cleared for caster booth viewers only.
    #[must_use]
    pub const fn caster_cleared(cleared_at_tick: u64) -> Self {
        Self {
            caster_authorized: true,
            cleared_at_tick,
        }
    }
}

/// Tier-1 public broadcast header replicated to all spectators and casters.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedBroadcastHeader {
    /// Delayed snapshot tick.
    pub tick: u64,
    /// Configured broadcast delay in ticks.
    pub delay_ticks: u32,
    /// Active turn player ID.
    pub active_turn_player: u32,
    /// Optional concise stack highlight headline.
    pub stack_highlight: Option<String>,
    /// Optional pinned moment bookmark headline.
    pub pinned_moment_headline: Option<String>,
}

/// Tier-1 public per-seat broadcast plate (zero hidden hand card names).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedBroadcastSeatPanel {
    /// Snapshot tick.
    pub tick: u64,
    /// Seat player ID.
    pub player_id: u32,
    /// Display name.
    pub display_name: String,
    /// Public life total.
    pub life: i32,
    /// Highest commander damage taken.
    pub commander_damage_taken: i32,
    /// Number of cards in hand (count only, never card names).
    pub hand_count: usize,
    /// Deterministic win-probability share in basis points (`0..=10_000`).
    pub win_prob_bps: u16,
}

/// Tier-2 delayed caster-booth hand reveal entity strictly requiring [`CasterBoothVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(CasterBoothVisibilityFilter)]
pub struct ReplicatedCasterHandPanel {
    /// Snapshot tick that cleared delay.
    pub tick: u64,
    /// Seat player ID.
    pub player_id: u32,
    /// Hand card names (only populated from delay-cleared caster frames).
    pub revealed_hand: Vec<String>,
}

/// Tier-3 server-only secret marker (library order / face-down exile) that MUST NEVER replicate.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ServerOnlyBroadcastSecret {
    /// Opaque audit tag.
    pub label: String,
}

/// Security metrics tracking fail-closed broadcast replication isolation.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BroadcastRedactionMetrics {
    /// Accidental `Replicated` markers stripped from [`ServerOnlyBroadcastSecret`] entities.
    pub secrets_stripped: u64,
    /// Unfiltered [`ReplicatedCasterHandPanel`] entities repaired to deny-all.
    pub missing_filters_repaired: u64,
    /// Public seat panel updates synced.
    pub public_panels_synced: u64,
    /// Delayed caster hand panels synced.
    pub caster_panels_synced: u64,
}

/// Root marker component for the Feathers spectator broadcast overlay panel.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorBroadcastRoot;

/// Marker component for the overlay header text line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BroadcastHeaderText;

/// Marker component attached to each rendered per-seat overlay row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BroadcastSeatRow {
    /// Player ID represented by this row.
    pub player_id: PlayerId,
    /// Current win-probability share in basis points (`0..=10_000`).
    pub win_prob_bps: u16,
    /// Whether this row currently displays delayed caster hand cards.
    pub shows_revealed_hand: bool,
}

/// Marker component attached to each pinned highlight clip row.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct BroadcastClipRow {
    /// Bookmark ID.
    pub bookmark_id: String,
    /// Starting tick.
    pub tick_start: u64,
}

/// ECS message pushing a new live table snapshot into the delay-gated feed.
#[derive(Message, Debug, Clone)]
pub struct BroadcastPushSnapshotEvent {
    /// Authoritative simulation tick.
    pub tick: u64,
    /// Seat zone snapshots (library order and face-down exile are stripped internally).
    pub snapshots: Vec<SeatZoneSnapshot>,
    /// Per-seat public broadcast telemetry.
    pub telemetry: Vec<SeatBroadcastTelemetry>,
    /// Active turn player.
    pub active_turn: PlayerId,
    /// Optional stack highlight headline.
    pub stack_highlight: Option<String>,
    /// Optional active clip bookmark.
    pub pinned_moment: Option<ClipBookmark>,
}

/// ECS message advancing the broadcast clock to `current_tick` to release cleared frames.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BroadcastAdvanceTickEvent {
    /// Current authoritative simulation tick.
    pub current_tick: u64,
}

/// ECS message toggling between `DelayRedacted` (public) and `CasterHandRevealDelayed` (booth).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BroadcastSetModeEvent {
    /// Desired overlay mode.
    pub mode: SpectatorOverlayMode,
}

/// ECS message pinning a highlight clip bookmark onto the broadcast reel.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct BroadcastPinClipEvent {
    /// Clip bookmark payload.
    pub clip: ClipBookmark,
}

/// ECS message emitted when a clip pin or broadcast operation fails validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct BroadcastActionErrorEvent {
    /// Human-readable error message.
    pub message: String,
}

/// Bevy ECS resource wrapping [`DelayedCasterFeed`], [`WinProbHistory`], and [`BroadcastClipReel`].
#[derive(Resource, Debug, Clone)]
pub struct SpectatorBroadcastState {
    /// Delay-gated broadcast feed.
    pub feed: DelayedCasterFeed,
    /// Integer basis-point win-probability history.
    pub win_prob_history: WinProbHistory,
    /// Chronological clip bookmark reel.
    pub clip_reel: BroadcastClipReel,
    /// Current overlay mode (`DelayRedacted` by default).
    pub mode: SpectatorOverlayMode,
    /// Most recent authoritative clock tick.
    pub current_tick: u64,
    /// Latest delay-cleared broadcast frame rendered in `self.mode`.
    pub active_frame: Option<BroadcastFrame>,
    /// Last error encountered.
    pub last_error: Option<String>,
    /// Monotonic revision bumped whenever HUD or replication updates are needed.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Number of `Update` ticks processed.
    pub update_ticks: u64,
    pending_public_frame: Option<BroadcastFrame>,
    pending_caster_frame: Option<BroadcastFrame>,
}

impl Default for SpectatorBroadcastState {
    fn default() -> Self {
        Self {
            feed: DelayedCasterFeed::new(DEFAULT_SPECTATOR_DELAY_TICKS),
            win_prob_history: WinProbHistory::new(),
            clip_reel: BroadcastClipReel::new("live-broadcast"),
            mode: SpectatorOverlayMode::DelayRedacted,
            current_tick: 0,
            active_frame: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
            pending_public_frame: None,
            pending_caster_frame: None,
        }
    }
}

impl SpectatorBroadcastState {
    fn rebuild_active_frame(&mut self) {
        self.active_frame = self.feed.build_frame(self.current_tick, self.mode);
        self.pending_public_frame = self
            .feed
            .build_frame(self.current_tick, SpectatorOverlayMode::DelayRedacted);
        self.pending_caster_frame = self.feed.build_frame(
            self.current_tick,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        );
        self.revision = self.revision.saturating_add(1);
    }
}

/// Bevy `0.20.1` plugin integrating delayed spectator/caster broadcasts with
/// `bevy_replicon` 3-tier redaction enforcement and a `bevy_feathers` overlay HUD.
#[derive(Debug, Default, Clone, Copy)]
pub struct SpectatorBroadcastBevyPlugin;

impl Plugin for SpectatorBroadcastBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.is_plugin_added::<ServerPlugin>() {
            app.add_plugins(RepliconPlugins.set(ServerPlugin::new(PostUpdate)));
        }

        // Tier 1 public broadcast state (no hidden hands).
        app.replicate::<ReplicatedBroadcastHeader>()
            .replicate::<ReplicatedBroadcastSeatPanel>();
        // Tier 2 delayed caster booth hands (strictly gated by `CasterBoothVisibilityFilter`).
        app.replicate_filtered::<ReplicatedCasterHandPanel, With<CasterBoothVisibilityFilter>>();
        // Tier 3 `ServerOnlyBroadcastSecret` is intentionally NEVER registered for replication.

        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_resource::<SpectatorBroadcastState>()
            .init_resource::<BroadcastRedactionMetrics>()
            .add_message::<BroadcastPushSnapshotEvent>()
            .add_message::<BroadcastAdvanceTickEvent>()
            .add_message::<BroadcastSetModeEvent>()
            .add_message::<BroadcastPinClipEvent>()
            .add_message::<BroadcastActionErrorEvent>()
            .add_systems(Startup, spawn_broadcast_hud)
            .add_systems(
                Update,
                (
                    process_broadcast_events,
                    flush_broadcast_replication,
                    sync_broadcast_hud,
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                audit_broadcast_redaction_isolation.before(ServerSystems::Send),
            );
    }
}

fn spawn_broadcast_hud(mut commands: Commands, state: Res<SpectatorBroadcastState>) {
    let root = commands
        .spawn((
            SpectatorBroadcastRoot,
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                row_gap: px(4.0),
                padding: UiRect::all(px(8.0)),
                ..Default::default()
            },
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        BroadcastHeaderText,
        Text::new(format_broadcast_header(&state)),
    ));
}

fn format_broadcast_header(state: &SpectatorBroadcastState) -> String {
    let mode = match state.mode {
        SpectatorOverlayMode::DelayRedacted => "DelayRedacted",
        SpectatorOverlayMode::CasterHandRevealDelayed => "CasterDelayed",
    };
    let shown_tick = state.active_frame.as_ref().map_or(0, |f| f.tick);
    format!(
        "Broadcast | Mode: {mode} | Tick: {}/{} | Clips: {}",
        shown_tick,
        state.current_tick,
        state.clip_reel.bookmarks().len()
    )
}

fn process_broadcast_events(
    mut state: ResMut<SpectatorBroadcastState>,
    mut pushes: MessageReader<BroadcastPushSnapshotEvent>,
    mut ticks: MessageReader<BroadcastAdvanceTickEvent>,
    mut modes: MessageReader<BroadcastSetModeEvent>,
    mut clips: MessageReader<BroadcastPinClipEvent>,
    mut errors: MessageWriter<BroadcastActionErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in clips.read() {
        match state.clip_reel.pin_moment(ev.clip.clone()) {
            Ok(_) => {
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(BroadcastActionErrorEvent { message });
            }
        }
    }

    for ev in pushes.read() {
        let win_inputs: Vec<WinProbInput> = ev
            .telemetry
            .iter()
            .map(|t| WinProbInput {
                player_id: t.player_id,
                life: t.life,
                hand_count: ev
                    .snapshots
                    .iter()
                    .find(|s| s.player_id == t.player_id)
                    .map_or(0, |s| s.hand.len()),
                board_threat: t.board_threat,
                commander_damage_taken: t.commander_damage_taken,
            })
            .collect();
        let _ = state.win_prob_history.record(ev.tick, &win_inputs);

        state.feed.push_snapshot(
            ev.tick,
            &ev.snapshots,
            &ev.telemetry,
            ev.active_turn,
            ev.stack_highlight.clone(),
            ev.pinned_moment.clone(),
        );
        if ev.tick > state.current_tick {
            state.current_tick = ev.tick;
        }
        dirty = true;
    }

    for ev in ticks.read() {
        if ev.current_tick >= state.current_tick {
            state.current_tick = ev.current_tick;
            dirty = true;
        }
    }

    for ev in modes.read() {
        if state.mode != ev.mode {
            state.mode = ev.mode;
            dirty = true;
        }
    }

    if dirty {
        state.rebuild_active_frame();
    }
}

fn flush_broadcast_replication(
    mut commands: Commands,
    mut state: ResMut<SpectatorBroadcastState>,
    mut metrics: ResMut<BroadcastRedactionMetrics>,
    old_headers: Query<Entity, With<ReplicatedBroadcastHeader>>,
    old_seats: Query<Entity, With<ReplicatedBroadcastSeatPanel>>,
    old_caster: Query<Entity, With<ReplicatedCasterHandPanel>>,
) {
    let public_frame = state.pending_public_frame.take();
    let caster_frame = state.pending_caster_frame.take();
    if public_frame.is_none() && caster_frame.is_none() {
        return;
    }

    for entity in old_headers
        .iter()
        .chain(old_seats.iter())
        .chain(old_caster.iter())
    {
        commands.entity(entity).despawn();
    }

    if let Some(frame) = public_frame {
        commands.spawn((
            Replicated,
            ReplicatedBroadcastHeader {
                tick: frame.tick,
                delay_ticks: frame.delay_ticks,
                active_turn_player: frame.active_turn.0,
                stack_highlight: frame.stack_highlight,
                pinned_moment_headline: frame.pinned_moment.map(|m| m.headline),
            },
        ));
        for seat in frame.seats {
            commands.spawn((
                Replicated,
                ReplicatedBroadcastSeatPanel {
                    tick: frame.tick,
                    player_id: seat.player_id.0,
                    display_name: seat.display_name,
                    life: seat.life,
                    commander_damage_taken: seat.commander_damage_taken,
                    hand_count: seat.hand_count,
                    win_prob_bps: seat.win_prob_bps,
                },
            ));
            metrics.public_panels_synced = metrics.public_panels_synced.saturating_add(1);
        }
    }

    if let Some(frame) = caster_frame {
        let cleared_tick = frame.tick;
        for seat in frame.seats {
            if let Some(hand) = seat.revealed_hand {
                commands.spawn((
                    Replicated,
                    CasterBoothVisibilityFilter::caster_cleared(cleared_tick),
                    ReplicatedCasterHandPanel {
                        tick: frame.tick,
                        player_id: seat.player_id.0,
                        revealed_hand: hand,
                    },
                ));
                metrics.caster_panels_synced = metrics.caster_panels_synced.saturating_add(1);
            }
        }
    }
}

fn sync_broadcast_hud(
    mut commands: Commands,
    mut state: ResMut<SpectatorBroadcastState>,
    roots: Query<Entity, With<SpectatorBroadcastRoot>>,
    mut headers: Query<&mut Text, With<BroadcastHeaderText>>,
    old_rows: Query<Entity, With<BroadcastSeatRow>>,
    old_clips: Query<Entity, With<BroadcastClipRow>>,
) {
    if state.synced_revision == state.revision {
        return;
    }
    let Some(root) = roots.iter().next() else {
        return;
    };

    for mut header in &mut headers {
        header.0 = format_broadcast_header(&state);
    }

    for entity in old_rows.iter().chain(old_clips.iter()) {
        commands.entity(entity).despawn();
    }

    if let Some(frame) = &state.active_frame {
        for seat in &frame.seats {
            let shows_revealed_hand = seat.revealed_hand.is_some();
            let pct_whole = u32::from(seat.win_prob_bps) / 100;
            commands.spawn((
                ChildOf(root),
                BroadcastSeatRow {
                    player_id: seat.player_id,
                    win_prob_bps: seat.win_prob_bps,
                    shows_revealed_hand,
                },
                Text::new(format!(
                    "{} | {} life | {}% | hand: {}",
                    seat.display_name, seat.life, pct_whole, seat.hand_count
                )),
            ));
        }
    }

    for clip in state.clip_reel.bookmarks() {
        commands.spawn((
            ChildOf(root),
            BroadcastClipRow {
                bookmark_id: clip.bookmark_id.clone(),
                tick_start: clip.tick_start,
            },
            Text::new(format!("[T{}] {}", clip.tick_start, clip.headline)),
        ));
    }

    state.synced_revision = state.revision;
}

/// Strips accidental `Replicated` from Tier-3 broadcast secrets and ensures every
/// delayed caster hand panel carries a [`CasterBoothVisibilityFilter`] before send.
pub fn audit_broadcast_redaction_isolation(
    mut commands: Commands,
    mut metrics: ResMut<BroadcastRedactionMetrics>,
    leaked_secrets: Query<Entity, (With<ServerOnlyBroadcastSecret>, With<Replicated>)>,
    unfiltered_caster: Query<
        Entity,
        (
            With<ReplicatedCasterHandPanel>,
            Without<CasterBoothVisibilityFilter>,
        ),
    >,
) {
    for entity in &leaked_secrets {
        commands.entity(entity).remove::<Replicated>();
        metrics.secrets_stripped = metrics.secrets_stripped.saturating_add(1);
    }
    for entity in &unfiltered_caster {
        commands
            .entity(entity)
            .insert(CasterBoothVisibilityFilter::deny_all());
        metrics.missing_filters_repaired = metrics.missing_filters_repaired.saturating_add(1);
    }
}
