//! Opt-in Bevy `0.20.1` + `bevy_replicon 0.45.11` + `bevy_feathers` plugin for
//! 4-player Commander table chat and secret alliance whispers with strict redaction.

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
use serde::{Deserialize, Serialize};

use crate::log::TableChatLog;
use crate::types::{
    ChatChannel, ProjectedChannel, ProjectedEntry, ProjectedFeed, QuickCallout, SeatId,
    TableChatConfig, WhisperPrivacyMode,
};

/// Seat visibility bitmask attached to private chat replication entities.
///
/// Defaults strictly to `0` (deny-all / server-only) so unauthorized clients
/// never receive private whisper or alliance payloads by omission.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChatSeatVisibilityFilter {
    /// Bit `seat.index()` is set only when that seat is authorized to read the entry.
    pub allowed_seat_mask: u8,
}

impl ChatSeatVisibilityFilter {
    /// Deny-all server-only filter (`mask == 0`).
    #[must_use]
    pub const fn server_only() -> Self {
        Self {
            allowed_seat_mask: 0,
        }
    }

    /// Authorizes strictly the sender and recipient of a private whisper.
    #[must_use]
    pub const fn whisper_pair(from: SeatId, to: SeatId) -> Self {
        let mask = (1u8 << from.index()) | (1u8 << to.index());
        Self {
            allowed_seat_mask: mask,
        }
    }

    /// Authorizes strictly the members of an alliance channel.
    #[must_use]
    pub fn alliance_members(members: &[SeatId]) -> Self {
        let mut mask = 0u8;
        for seat in members {
            mask |= 1u8 << seat.index();
        }
        Self {
            allowed_seat_mask: mask,
        }
    }

    /// Returns `true` iff `seat` is explicitly authorized.
    #[must_use]
    pub const fn allows_seat(self, seat: SeatId) -> bool {
        (self.allowed_seat_mask & (1u8 << seat.index())) != 0
    }
}

/// Tier-1 replicated public chat entry (`PublicTable` and `QuickCallout` only).
///
/// Private whisper/alliance text, targets, and global `message_id`s are never carried here.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedPublicChatEntry {
    /// Contiguous public display index.
    pub display_index: u64,
    /// Authoritative simulation tick.
    pub tick: u64,
    /// Sender seat index (`0..4`).
    pub sender_seat: u8,
    /// Channel kind (`"public_table"` or `"quick_callout"`).
    pub channel_tag: String,
    /// Optional quick callout target seat index.
    pub callout_target_seat: Option<u8>,
    /// Validated, spoiler-filtered text.
    pub text: String,
}

/// Tier-2 replicated private chat entry strictly requiring [`ChatSeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(ChatSeatVisibilityFilter)]
pub struct ReplicatedPrivateChatEntry {
    /// Tick when the private entry was authored.
    pub tick: u64,
    /// Sender seat index (`0..4`).
    pub sender_seat: u8,
    /// `true` for 1-to-1 whisper, `false` for alliance channel.
    pub is_whisper: bool,
    /// Validated, spoiler-filtered private body.
    pub text: String,
}

/// Tier-3 server-only marker for unredacted chat secrets that MUST NEVER replicate.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ServerOnlyChatSecret {
    /// Opaque diagnostic label for server-side auditing.
    pub label: String,
}

/// Security metrics tracking fail-closed chat replication enforcement.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TableChatRedactionMetrics {
    /// Number of accidental `Replicated` markers stripped from [`ServerOnlyChatSecret`] entities.
    pub secrets_stripped: u64,
    /// Number of [`ReplicatedPrivateChatEntry`] entities repaired to deny-all mask `0`.
    pub missing_filters_repaired: u64,
    /// Number of public replication entities synced from the authoritative log.
    pub public_entities_synced: u64,
    /// Number of private filtered replication entities spawned (with strict masks).
    pub private_entities_synced: u64,
}

/// Root marker component for the Feathers-styled table chat HUD panel.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TableChatHudRoot;

/// Marker component for the HUD header summarizing active viewer and privacy policy.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TableChatHeaderText;

/// Marker component attached to each rendered projected chat row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableChatRow {
    /// Contiguous viewer-local display index.
    pub display_index: u64,
    /// `true` for opaque redacted stubs in `RedactedStub` mode.
    pub is_redacted_stub: bool,
}

/// ECS message submitting a validated chat entry through [`TableChatLog`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ChatSendMessageEvent {
    /// Authoring seat.
    pub sender: SeatId,
    /// Target channel.
    pub channel: ChatChannel,
    /// Monotonic simulation tick.
    pub tick: u64,
    /// Message text (overridden by `callout.default_text()` for quick callouts).
    pub text: String,
}

/// ECS message switching the local HUD viewer (`Some(seat)` or `None` for spectator).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatSetViewerEvent {
    /// Target viewer seat, or `None` for spectator projection.
    pub viewer: Option<SeatId>,
}

/// ECS message updating the whisper privacy mode (`StrictHidden` vs `RedactedStub`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatTogglePrivacyModeEvent {
    /// Privacy policy to apply.
    pub mode: WhisperPrivacyMode,
}

/// ECS message emitted when a chat send fails rate-limiting, spoiler filtering, or validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ChatActionErrorEvent {
    /// Human-readable error message from [`TableChatError`](crate::TableChatError).
    pub message: String,
}

/// Authoritative Bevy ECS resource wrapping [`TableChatLog`] and viewer-redacted HUD state.
#[derive(Resource, Debug, Clone)]
pub struct TableChatWhispersState {
    /// Authoritative bounded chat log.
    pub log: TableChatLog,
    /// Current HUD viewer (`None` = spectator).
    pub viewer: Option<SeatId>,
    /// Strictly redacted projection for `viewer`.
    pub projected_feed: ProjectedFeed,
    /// Most recent validation or rate-limit error.
    pub last_error: Option<String>,
    /// Monotonic revision bumped whenever projected HUD rows change.
    pub revision: u64,
    /// Last revision materialized into Feathers UI entities.
    pub synced_revision: u64,
    /// Number of `Update` ticks processed.
    pub update_ticks: u64,
    /// Pending replication entities derived from newly accepted messages.
    pending_replication: Vec<PendingReplication>,
}

#[derive(Debug, Clone)]
enum PendingReplication {
    Public(ReplicatedPublicChatEntry),
    Private(ChatSeatVisibilityFilter, ReplicatedPrivateChatEntry),
}

impl Default for TableChatWhispersState {
    fn default() -> Self {
        let log = TableChatLog::new(TableChatConfig::default())
            .expect("default TableChatConfig must be valid");
        let projected_feed = log.project_for_spectator();
        Self {
            log,
            viewer: None,
            projected_feed,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
            pending_replication: Vec::new(),
        }
    }
}

impl TableChatWhispersState {
    /// Creates state with a custom validated [`TableChatLog`] and initial viewer.
    #[must_use]
    pub fn with_log(log: TableChatLog, viewer: Option<SeatId>) -> Self {
        let projected_feed = match viewer {
            Some(seat) => log.project_for_seat(seat),
            None => log.project_for_spectator(),
        };
        Self {
            log,
            viewer,
            projected_feed,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
            pending_replication: Vec::new(),
        }
    }

    fn refresh_projection(&mut self) {
        self.projected_feed = match self.viewer {
            Some(seat) => self.log.project_for_seat(seat),
            None => self.log.project_for_spectator(),
        };
        self.revision = self.revision.saturating_add(1);
    }

    fn queue_replication_for_latest(
        &mut self,
        sender: SeatId,
        channel: &ChatChannel,
        tick: u64,
        text: &str,
    ) {
        match channel {
            ChatChannel::PublicTable => {
                let display_index = self.log.project_for_spectator().entries.len() as u64;
                self.pending_replication.push(PendingReplication::Public(
                    ReplicatedPublicChatEntry {
                        display_index: display_index.saturating_sub(1),
                        tick,
                        sender_seat: sender.index(),
                        channel_tag: "public_table".to_owned(),
                        callout_target_seat: None,
                        text: text.to_owned(),
                    },
                ));
            }
            ChatChannel::QuickCallout { callout, target } => {
                let display_index = self.log.project_for_spectator().entries.len() as u64;
                self.pending_replication.push(PendingReplication::Public(
                    ReplicatedPublicChatEntry {
                        display_index: display_index.saturating_sub(1),
                        tick,
                        sender_seat: sender.index(),
                        channel_tag: format!("quick_callout:{}", callout.as_str()),
                        callout_target_seat: target.map(SeatId::index),
                        text: callout.default_text().to_owned(),
                    },
                ));
            }
            ChatChannel::Whisper { from, to } => {
                let filter = ChatSeatVisibilityFilter::whisper_pair(*from, *to);
                self.pending_replication.push(PendingReplication::Private(
                    filter,
                    ReplicatedPrivateChatEntry {
                        tick,
                        sender_seat: sender.index(),
                        is_whisper: true,
                        text: text.to_owned(),
                    },
                ));
            }
            ChatChannel::Alliance { members } => {
                let filter = ChatSeatVisibilityFilter::alliance_members(members);
                self.pending_replication.push(PendingReplication::Private(
                    filter,
                    ReplicatedPrivateChatEntry {
                        tick,
                        sender_seat: sender.index(),
                        is_whisper: false,
                        text: text.to_owned(),
                    },
                ));
            }
        }
    }
}

/// Bevy `0.20.1` plugin integrating [`TableChatLog`] with `bevy_replicon` 3-tier
/// redaction enforcement and a `bevy_feathers` chat HUD panel.
#[derive(Debug, Default, Clone, Copy)]
pub struct TableChatWhispersBevyPlugin;

impl Plugin for TableChatWhispersBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.is_plugin_added::<ServerPlugin>() {
            app.add_plugins(RepliconPlugins.set(ServerPlugin::new(PostUpdate)));
        }

        // Tier 1 public chat replication (zero private whispers/alliances).
        app.replicate::<ReplicatedPublicChatEntry>();
        // Tier 2 private whisper/alliance replication (strictly gated by seat visibility mask).
        app.replicate_filtered::<ReplicatedPrivateChatEntry, With<ChatSeatVisibilityFilter>>();
        // Tier 3 `ServerOnlyChatSecret` is intentionally NEVER registered for replication.

        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_resource::<TableChatWhispersState>()
            .init_resource::<TableChatRedactionMetrics>()
            .add_message::<ChatSendMessageEvent>()
            .add_message::<ChatSetViewerEvent>()
            .add_message::<ChatTogglePrivacyModeEvent>()
            .add_message::<ChatActionErrorEvent>()
            .add_systems(Startup, spawn_table_chat_hud)
            .add_systems(
                Update,
                (
                    process_chat_messages,
                    flush_chat_replication_entities,
                    sync_table_chat_hud,
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                audit_chat_redaction_isolation.before(ServerSystems::Send),
            );
    }
}

fn spawn_table_chat_hud(mut commands: Commands, state: Res<TableChatWhispersState>) {
    let root = commands
        .spawn((
            TableChatHudRoot,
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
        TableChatHeaderText,
        Text::new(format_chat_header(&state)),
    ));
}

fn format_chat_header(state: &TableChatWhispersState) -> String {
    let viewer = match state.viewer {
        Some(seat) => format!("Seat {}", seat.index()),
        None => "Spectator".to_owned(),
    };
    let mode = match state.log.config().privacy_mode {
        WhisperPrivacyMode::StrictHidden => "StrictHidden",
        WhisperPrivacyMode::RedactedStub => "RedactedStub",
    };
    format!(
        "Table Chat | Viewer: {viewer} | Mode: {mode} | Visible: {}",
        state.projected_feed.entries.len()
    )
}

fn format_projected_entry(entry: &ProjectedEntry) -> String {
    match entry {
        ProjectedEntry::Visible {
            sender,
            channel,
            text,
            ..
        } => {
            let prefix = match channel {
                ProjectedChannel::PublicTable => format!("[S{}]", sender.index()),
                ProjectedChannel::Whisper { from, to } => {
                    format!("[Whisper S{}->S{}]", from.index(), to.index())
                }
                ProjectedChannel::Alliance { members } => {
                    let ids: Vec<String> = members.iter().map(|s| s.index().to_string()).collect();
                    format!("[Alliance {}]", ids.join(","))
                }
                ProjectedChannel::QuickCallout { callout, target } => match target {
                    Some(t) => format!(
                        "[Callout S{}->S{} {}]",
                        sender.index(),
                        t.index(),
                        callout.as_str()
                    ),
                    None => format!("[Callout S{} {}]", sender.index(), callout.as_str()),
                },
            };
            format!("{prefix} {}", text.replace('\u{2014}', "-"))
        }
        ProjectedEntry::Redacted { display_index, .. } => {
            format!("[Redacted #{display_index}]")
        }
    }
}

fn process_chat_messages(
    mut state: ResMut<TableChatWhispersState>,
    mut sends: MessageReader<ChatSendMessageEvent>,
    mut viewer_changes: MessageReader<ChatSetViewerEvent>,
    mut mode_changes: MessageReader<ChatTogglePrivacyModeEvent>,
    mut errors: MessageWriter<ChatActionErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in sends.read() {
        let send_text = match &ev.channel {
            ChatChannel::QuickCallout { callout, .. } => QuickCallout::default_text(*callout),
            _ => ev.text.as_str(),
        };
        match state
            .log
            .send_message(ev.sender, ev.channel.clone(), ev.tick, send_text)
        {
            Ok(_) => {
                state.last_error = None;
                state.queue_replication_for_latest(
                    ev.sender,
                    &ev.channel,
                    ev.tick,
                    send_text.trim(),
                );
                dirty = true;
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(ChatActionErrorEvent { message });
            }
        }
    }

    for ev in viewer_changes.read() {
        if state.viewer != ev.viewer {
            state.viewer = ev.viewer;
            dirty = true;
        }
    }

    for ev in mode_changes.read() {
        if state.log.config().privacy_mode != ev.mode {
            state.log.set_privacy_mode(ev.mode);
            dirty = true;
        }
    }

    if dirty {
        state.refresh_projection();
    }
}

fn flush_chat_replication_entities(
    mut commands: Commands,
    mut state: ResMut<TableChatWhispersState>,
    mut metrics: ResMut<TableChatRedactionMetrics>,
) {
    let pending = std::mem::take(&mut state.pending_replication);
    for item in pending {
        match item {
            PendingReplication::Public(entry) => {
                commands.spawn((Replicated, entry));
                metrics.public_entities_synced = metrics.public_entities_synced.saturating_add(1);
            }
            PendingReplication::Private(filter, entry) => {
                commands.spawn((Replicated, filter, entry));
                metrics.private_entities_synced = metrics.private_entities_synced.saturating_add(1);
            }
        }
    }
}

fn sync_table_chat_hud(
    mut commands: Commands,
    mut state: ResMut<TableChatWhispersState>,
    roots: Query<Entity, With<TableChatHudRoot>>,
    mut headers: Query<&mut Text, With<TableChatHeaderText>>,
    existing_rows: Query<Entity, With<TableChatRow>>,
) {
    if state.synced_revision == state.revision {
        return;
    }
    let Some(root) = roots.iter().next() else {
        return;
    };

    for mut header in &mut headers {
        header.0 = format_chat_header(&state);
    }

    for entity in &existing_rows {
        commands.entity(entity).despawn();
    }

    for entry in &state.projected_feed.entries {
        let (display_index, is_redacted_stub) = match entry {
            ProjectedEntry::Visible { display_index, .. } => (*display_index, false),
            ProjectedEntry::Redacted { display_index, .. } => (*display_index, true),
        };
        commands.spawn((
            ChildOf(root),
            TableChatRow {
                display_index,
                is_redacted_stub,
            },
            Text::new(format_projected_entry(entry)),
        ));
    }

    state.synced_revision = state.revision;
}

/// Strips accidental `Replicated` from Tier-3 chat secrets and repairs any private entry
/// missing a visibility filter to deny-all mask `0` before `ServerSystems::Send`.
pub fn audit_chat_redaction_isolation(
    mut commands: Commands,
    mut metrics: ResMut<TableChatRedactionMetrics>,
    leaked_secrets: Query<Entity, (With<ServerOnlyChatSecret>, With<Replicated>)>,
    unfiltered_private: Query<
        Entity,
        (
            With<ReplicatedPrivateChatEntry>,
            Without<ChatSeatVisibilityFilter>,
        ),
    >,
) {
    for entity in &leaked_secrets {
        commands.entity(entity).remove::<Replicated>();
        metrics.secrets_stripped = metrics.secrets_stripped.saturating_add(1);
    }
    for entity in &unfiltered_private {
        commands
            .entity(entity)
            .insert(ChatSeatVisibilityFilter::server_only());
        metrics.missing_filters_repaired = metrics.missing_filters_repaired.saturating_add(1);
    }
}
