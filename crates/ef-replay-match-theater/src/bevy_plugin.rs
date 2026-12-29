//! Opt-in Bevy `0.20.1` plugin wiring [`ReplayTheaterPlayer`] to a
//! `bevy_feathers` theater HUD and a `bevy_animation` playback bridge.

use bevy::animation::AnimationPlayer;
use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::time::Time;
use bevy::ui::widget::Text;
use bevy::ui::{Display, FlexDirection, Node, UiRect, px};

use crate::highlights::HighlightMarker;
use crate::perspective::PerspectiveMode;
use crate::player::{
    DEFAULT_CHECKPOINT_INTERVAL, PlaybackControl, PlaybackState, ReplayTheaterPlayer,
};
use crate::schema::parse_efreplay_jsonl;

/// Root marker component for the Feathers replay theater HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReplayTheaterRoot;

/// Marker component for the replay theater header text.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReplayHeaderText;

/// Marker component for the replay timeline progress readout.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReplayTimelineText;

/// Marker component attached to each auto-bookmarked highlight row in the theater UI.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ReplayHighlightRow {
    /// Zero-based bookmark index.
    pub index: usize,
    /// Starting frame of this highlight bookmark.
    pub start_frame: usize,
    /// Headline label.
    pub label: String,
}

/// Bridge component synchronizing [`ReplayTheaterPlayer`] timeline progress and speed
/// with an optional Bevy [`AnimationPlayer`] rig on the same entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ReplayAnimationBridge {
    /// Current zero-based replay frame.
    pub current_frame: usize,
    /// Total replay frames (`0` when unloaded).
    pub total_frames: usize,
    /// Playback speed multiplier synced from basis points (`10_000` = `1.0`).
    pub speed_scale: f32,
    /// Whether the replay timeline is actively advancing.
    pub is_playing: bool,
    /// Semantic cue clip name derived from the current frame or active highlight.
    pub active_clip_name: String,
    /// `true` when an [`AnimationPlayer`] component is attached to this entity.
    pub has_animation_player: bool,
}

impl Default for ReplayAnimationBridge {
    fn default() -> Self {
        Self {
            current_frame: 0,
            total_frames: 0,
            speed_scale: 1.0,
            is_playing: false,
            active_clip_name: "replay_idle".to_owned(),
            has_animation_player: false,
        }
    }
}

/// ECS message loading a `.efreplay` JSONL transcript into [`ReplayMatchTheaterState`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ReplayLoadJsonlEvent {
    /// Raw `.efreplay` JSONL payload.
    pub jsonl: String,
    /// Checkpoint spacing (`0` uses [`DEFAULT_CHECKPOINT_INTERVAL`]).
    pub checkpoint_interval: usize,
}

/// ECS message dispatching a typed [`PlaybackControl`] command.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayControlEvent {
    /// Transport/scrub command.
    pub control: PlaybackControl,
}

/// ECS message switching the active Fog-of-War perspective mode.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaySetPerspectiveEvent {
    /// Desired viewer perspective (`SpectatorPublic`, `Seat(n)`, or `Omniscient`).
    pub mode: PerspectiveMode,
}

/// ECS message emitted when loading or controlling a replay fails validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ReplayActionErrorEvent {
    /// Human-readable error message from [`ReplayTheaterError`](crate::ReplayTheaterError).
    pub message: String,
}

/// Bevy ECS resource managing the active [`ReplayTheaterPlayer`] and theater UI state.
#[derive(Resource, Debug, Clone)]
pub struct ReplayMatchTheaterState {
    /// Loaded replay theater player, if any.
    pub player: Option<ReplayTheaterPlayer>,
    /// Base duration of one replay frame in milliseconds at `1x` speed.
    pub base_frame_ms: u64,
    /// Last error emitted by loading or control dispatch.
    pub last_error: Option<String>,
    /// Monotonic revision bumped whenever HUD or animation state changes.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Number of `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for ReplayMatchTheaterState {
    fn default() -> Self {
        Self {
            player: None,
            base_frame_ms: 500,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

/// Bevy `0.20.1` plugin integrating [`ReplayTheaterPlayer`] with `bevy_feathers`
/// theater controls and `bevy_animation` playback bridge components.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReplayMatchTheaterBevyPlugin;

impl Plugin for ReplayMatchTheaterBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_resource::<ReplayMatchTheaterState>()
            .add_message::<ReplayLoadJsonlEvent>()
            .add_message::<ReplayControlEvent>()
            .add_message::<ReplaySetPerspectiveEvent>()
            .add_message::<ReplayActionErrorEvent>()
            .add_systems(Startup, spawn_replay_theater_hud)
            .add_systems(
                Update,
                (
                    process_replay_events,
                    tick_replay_playback,
                    sync_replay_animation_bridges,
                    sync_replay_theater_hud,
                )
                    .chain(),
            );
    }
}

fn spawn_replay_theater_hud(mut commands: Commands, state: Res<ReplayMatchTheaterState>) {
    let root = commands
        .spawn((
            ReplayTheaterRoot,
            ReplayAnimationBridge::default(),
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
        ReplayHeaderText,
        Text::new(format_replay_header(&state)),
    ));
    commands.spawn((
        ChildOf(root),
        ReplayTimelineText,
        Text::new(format_replay_timeline(&state)),
    ));
}

fn format_replay_header(state: &ReplayMatchTheaterState) -> String {
    match &state.player {
        Some(player) => format!(
            "Replay Theater | {} | {:?}",
            player.parsed_replay().header.room_name,
            player.perspective()
        ),
        None => "Replay Theater | No replay loaded".to_owned(),
    }
}

fn format_replay_timeline(state: &ReplayMatchTheaterState) -> String {
    match &state.player {
        Some(player) => format!(
            "Frame {}/{} | {:?} | {} | Highlights: {}",
            player.current_frame(),
            player.max_frame(),
            player.playback_state(),
            player.speed().label(),
            player.highlights().len()
        ),
        None => "Frame 0/0 | Paused | 1x | Highlights: 0".to_owned(),
    }
}

fn process_replay_events(
    mut state: ResMut<ReplayMatchTheaterState>,
    mut loads: MessageReader<ReplayLoadJsonlEvent>,
    mut controls: MessageReader<ReplayControlEvent>,
    mut perspectives: MessageReader<ReplaySetPerspectiveEvent>,
    mut errors: MessageWriter<ReplayActionErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in loads.read() {
        let interval = if ev.checkpoint_interval == 0 {
            DEFAULT_CHECKPOINT_INTERVAL
        } else {
            ev.checkpoint_interval
        };
        match parse_efreplay_jsonl(&ev.jsonl)
            .and_then(|parsed| ReplayTheaterPlayer::from_parsed_with_interval(parsed, interval))
        {
            Ok(player) => {
                state.player = Some(player);
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(ReplayActionErrorEvent { message });
            }
        }
    }

    for ev in perspectives.read() {
        if let Some(player) = state.player.as_mut() {
            player.set_perspective(ev.mode);
            dirty = true;
        }
    }

    for ev in controls.read() {
        if let Some(player) = state.player.as_mut() {
            match player.apply_control(ev.control) {
                Ok(_) => {
                    state.last_error = None;
                    dirty = true;
                }
                Err(err) => {
                    let message = err.to_string();
                    state.last_error = Some(message.clone());
                    errors.write(ReplayActionErrorEvent { message });
                }
            }
        } else {
            let message = "no replay loaded".to_owned();
            state.last_error = Some(message.clone());
            errors.write(ReplayActionErrorEvent { message });
        }
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

fn tick_replay_playback(
    time: Option<Res<Time>>,
    mut state: ResMut<ReplayMatchTheaterState>,
    mut errors: MessageWriter<ReplayActionErrorEvent>,
) {
    let Some(time) = time else {
        return;
    };
    let elapsed_ms = u64::try_from(time.delta().as_millis()).unwrap_or(u64::MAX);
    if elapsed_ms == 0 {
        return;
    }
    let base_frame_ms = state.base_frame_ms;
    let Some(player) = state.player.as_mut() else {
        return;
    };
    if player.playback_state() != PlaybackState::Playing {
        return;
    }
    match player.advance_elapsed_ms(elapsed_ms, base_frame_ms) {
        Ok(advanced) if advanced > 0 => {
            state.revision = state.revision.saturating_add(1);
        }
        Ok(_) => {}
        Err(err) => {
            let message = err.to_string();
            state.last_error = Some(message.clone());
            errors.write(ReplayActionErrorEvent { message });
        }
    }
}

fn active_clip_for_player(player: &ReplayTheaterPlayer) -> String {
    let frame = player.current_frame();
    if let Some(marker) = player
        .highlights()
        .iter()
        .find(|h| frame >= h.start_frame && frame <= h.end_frame)
    {
        return format!("highlight_{:?}", marker.kind).to_ascii_lowercase();
    }
    player
        .keyframe(frame)
        .map_or_else(|| "replay_frame".to_owned(), |kf| kf.command_label.clone())
}

fn sync_replay_animation_bridges(
    state: Res<ReplayMatchTheaterState>,
    mut bridges: Query<(&mut ReplayAnimationBridge, Option<&AnimationPlayer>)>,
) {
    for (mut bridge, anim_player) in &mut bridges {
        bridge.has_animation_player = anim_player.is_some();
        if let Some(player) = &state.player {
            bridge.current_frame = player.current_frame();
            bridge.total_frames = player.frame_count();
            bridge.speed_scale = player.speed_bps() as f32 / 10_000.0;
            bridge.is_playing = player.playback_state() == PlaybackState::Playing;
            bridge.active_clip_name = active_clip_for_player(player);
        } else {
            bridge.current_frame = 0;
            bridge.total_frames = 0;
            bridge.speed_scale = 1.0;
            bridge.is_playing = false;
            bridge.active_clip_name = "replay_idle".to_owned();
        }
    }
}

fn sync_replay_theater_hud(
    mut commands: Commands,
    mut state: ResMut<ReplayMatchTheaterState>,
    roots: Query<Entity, With<ReplayTheaterRoot>>,
    mut headers: Query<&mut Text, With<ReplayHeaderText>>,
    mut timelines: Query<
        &mut Text,
        (
            With<ReplayTimelineText>,
            bevy::ecs::query::Without<ReplayHeaderText>,
        ),
    >,
    old_highlights: Query<Entity, With<ReplayHighlightRow>>,
) {
    if state.synced_revision == state.revision {
        return;
    }
    let Some(root) = roots.iter().next() else {
        return;
    };

    for mut header in &mut headers {
        header.0 = format_replay_header(&state);
    }
    for mut timeline in &mut timelines {
        timeline.0 = format_replay_timeline(&state);
    }

    for entity in &old_highlights {
        commands.entity(entity).despawn();
    }

    if let Some(player) = &state.player {
        let highlights: &[HighlightMarker] = player.highlights();
        for (index, marker) in highlights.iter().enumerate() {
            commands.spawn((
                ChildOf(root),
                ReplayHighlightRow {
                    index,
                    start_frame: marker.start_frame,
                    label: marker.title.clone(),
                },
                Text::new(format!("[F{}] {}", marker.start_frame, marker.title)),
            ));
        }
    }

    state.synced_revision = state.revision;
}
