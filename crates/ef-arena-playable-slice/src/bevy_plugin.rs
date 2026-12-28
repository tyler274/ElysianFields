//! Opt-in Bevy `0.20.1` plugin wiring the playable arena slice lifecycle onto
//! `bevy_state` (`States`) and a minimal `bevy_ui` status overlay.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, State, States};
use bevy::ui::widget::Text;
use bevy::ui::{AlignItems, BackgroundColor, Display, FlexDirection, Node, UiRect, px};
use ef_arena_table_ux::{ArenaTableLayoutFrame, TacticalClarityMode};

use crate::{
    DEFAULT_PLAYER_NAME, DEFAULT_SLICE_SEED, PlayableArenaSliceReport, SlicePhase,
    build_playable_table_frame, run_playable_arena_slice_showcase,
};

/// Ordered [`Update`] sets registered by [`ArenaPlayableSliceBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayableSliceSystemSet {
    /// Process lifecycle, showcase run, and clarity toggle messages.
    ApplyEvents,
    /// Materialize updated phase and metric labels into `bevy_ui` nodes.
    SyncUi,
}

/// Top-level `bevy_state` enum mirroring [`SlicePhase`] for the playable arena slice.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlayableSliceState {
    /// Initial landing screen before onboarding begins.
    #[default]
    Onboarding,
    /// Guided tutorial lesson active with adaptive coaching.
    TutorialHandHolding,
    /// Live match table running with ECS tabletop and renderer metrics.
    LiveMatchTable,
    /// Post-match victory state after settlement.
    VictorySettled,
    /// Clean rematch session active.
    RematchActive,
    /// Returned cleanly to title screen after rematch completion.
    ReturnedToTitle,
}

impl From<SlicePhase> for PlayableSliceState {
    fn from(value: SlicePhase) -> Self {
        match value {
            SlicePhase::Onboarding => Self::Onboarding,
            SlicePhase::TutorialHandHolding => Self::TutorialHandHolding,
            SlicePhase::LiveMatchTable => Self::LiveMatchTable,
            SlicePhase::VictorySettled => Self::VictorySettled,
            SlicePhase::RematchActive => Self::RematchActive,
            SlicePhase::ReturnedToTitle => Self::ReturnedToTitle,
        }
    }
}

impl From<PlayableSliceState> for SlicePhase {
    fn from(value: PlayableSliceState) -> Self {
        match value {
            PlayableSliceState::Onboarding => Self::Onboarding,
            PlayableSliceState::TutorialHandHolding => Self::TutorialHandHolding,
            PlayableSliceState::LiveMatchTable => Self::LiveMatchTable,
            PlayableSliceState::VictorySettled => Self::VictorySettled,
            PlayableSliceState::RematchActive => Self::RematchActive,
            PlayableSliceState::ReturnedToTitle => Self::ReturnedToTitle,
        }
    }
}

impl PlayableSliceState {
    /// Human-readable phase label rendered in the `bevy_ui` status overlay.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Onboarding => "Onboarding",
            Self::TutorialHandHolding => "Tutorial",
            Self::LiveMatchTable => "Live Match",
            Self::VictorySettled => "Victory",
            Self::RematchActive => "Rematch",
            Self::ReturnedToTitle => "Title",
        }
    }
}

/// ECS message triggering a deterministic transition of [`PlayableSliceState`].
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionSlicePhaseEvent {
    /// Target phase to enter via `NextState<PlayableSliceState>`.
    pub next_phase: SlicePhase,
}

/// ECS message requesting a full deterministic run of [`run_playable_arena_slice_showcase`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RunPlayableSliceEvent {
    /// Deterministic seed used for the table frame preview.
    pub seed: u64,
    /// Player display name shown in the HUD header.
    pub player_name: String,
    /// Token count to synthesize for the active tabletop layout frame.
    pub token_count: u32,
}

impl Default for RunPlayableSliceEvent {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SLICE_SEED,
            player_name: DEFAULT_PLAYER_NAME.to_owned(),
            token_count: 24,
        }
    }
}

/// ECS message toggling the active [`TacticalClarityMode`] on the slice preview frame.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToggleSliceClarityEvent;

/// Root marker component for the minimal `bevy_ui` playable slice HUD container.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayableSliceHudRoot;

/// Marker component for the phase status line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayableSlicePhaseText;

/// Marker component for the compact metrics summary line.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayableSliceMetricsText;

/// ECS resource holding the latest playable slice report, table frame, and HUD state.
#[derive(Resource, Debug, Clone)]
pub struct PlayableSliceResource {
    /// Current logical phase mirrored into [`PlayableSliceState`].
    pub current_phase: SlicePhase,
    /// Display name for the active player.
    pub player_name: String,
    /// Seed currently driving frame synthesis.
    pub seed: u64,
    /// Latest live tabletop preview frame, if constructed.
    pub active_frame: Option<ArenaTableLayoutFrame>,
    /// Latest consolidated showcase report, if executed.
    pub last_report: Option<PlayableArenaSliceReport>,
    /// Most recent error string produced by message handlers.
    pub last_error: Option<String>,
    /// Monotonic revision triggering UI text synchronization.
    pub revision: u64,
    /// Last revision synced into `bevy_ui` nodes.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for PlayableSliceResource {
    fn default() -> Self {
        let active_frame = build_playable_table_frame(1, 24, TacticalClarityMode::Cinematic3d).ok();
        Self {
            current_phase: SlicePhase::Onboarding,
            player_name: DEFAULT_PLAYER_NAME.to_owned(),
            seed: DEFAULT_SLICE_SEED,
            active_frame,
            last_report: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl PlayableSliceResource {
    /// Formats the phase status text line.
    #[must_use]
    pub fn phase_label(&self) -> String {
        let state = PlayableSliceState::from(self.current_phase);
        let clarity = self
            .active_frame
            .as_ref()
            .map(|frame| format!("{:?}", frame.clarity_mode))
            .unwrap_or_else(|| "None".to_owned());
        format!(
            "Playable Slice | Player: {} | Phase: {} | Clarity: {clarity}",
            self.player_name,
            state.label()
        )
    }

    /// Formats the compact slice metrics summary line.
    #[must_use]
    pub fn metrics_label(&self) -> String {
        match &self.last_report {
            Some(report) => format!(
                "Checks: {} | Tokens: {} | WCAG: {} | Schedule: {} | Digest: {:016x}",
                if report.all_checks_passed {
                    "PASS"
                } else {
                    "FAIL"
                },
                report.swarm_clarity.seeded_tokens,
                if report.swarm_clarity.all_wcag_profiles_passed {
                    "OK"
                } else {
                    "FAIL"
                },
                if report.schedule_audit.all_schedules_conflict_free {
                    "CLEAN"
                } else {
                    "CONFLICT"
                },
                report.report_digest
            ),
            None => format!(
                "Checks: IDLE | Seed: {:016x} | Clusters: {}",
                self.seed,
                self.active_frame.as_ref().map_or(0, |f| f.clusters.len())
            ),
        }
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing `bevy_state` phase transitions and a
/// lightweight `bevy_ui` status overlay for the playable arena slice.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaPlayableSliceBevyPlugin;

impl Plugin for ArenaPlayableSliceBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.world().contains_resource::<State<PlayableSliceState>>() {
            app.init_state::<PlayableSliceState>();
        }
        if !app.world().contains_resource::<PlayableSliceResource>() {
            app.init_resource::<PlayableSliceResource>();
        }

        app.add_message::<TransitionSlicePhaseEvent>()
            .add_message::<RunPlayableSliceEvent>()
            .add_message::<ToggleSliceClarityEvent>()
            .configure_sets(
                Update,
                PlayableSliceSystemSet::ApplyEvents.before(PlayableSliceSystemSet::SyncUi),
            )
            .add_systems(Startup, spawn_playable_slice_hud)
            .add_systems(
                Update,
                apply_playable_slice_events.in_set(PlayableSliceSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                sync_playable_slice_hud.in_set(PlayableSliceSystemSet::SyncUi),
            );
    }
}

fn spawn_playable_slice_hud(
    mut commands: Commands,
    existing: Query<Entity, With<PlayableSliceHudRoot>>,
    state: Res<PlayableSliceResource>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            PlayableSliceHudRoot,
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: px(2),
                padding: UiRect::all(px(6)),
                ..Default::default()
            },
            BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.88)),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        PlayableSlicePhaseText,
        Text::new(state.phase_label()),
        Node::default(),
    ));

    commands.spawn((
        ChildOf(root),
        PlayableSliceMetricsText,
        Text::new(state.metrics_label()),
        Node::default(),
    ));
}

fn apply_playable_slice_events(
    mut phase_events: MessageReader<TransitionSlicePhaseEvent>,
    mut run_events: MessageReader<RunPlayableSliceEvent>,
    mut clarity_events: MessageReader<ToggleSliceClarityEvent>,
    mut res: ResMut<PlayableSliceResource>,
    mut next_state: ResMut<NextState<PlayableSliceState>>,
) {
    res.update_ticks = res.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in phase_events.read() {
        res.current_phase = ev.next_phase;
        next_state.set(PlayableSliceState::from(ev.next_phase));
        res.last_error = None;
        dirty = true;
    }

    for ev in run_events.read() {
        res.seed = ev.seed;
        res.player_name.clone_from(&ev.player_name);
        match build_playable_table_frame(1, ev.token_count, TacticalClarityMode::Cinematic3d) {
            Ok(frame) => {
                res.active_frame = Some(frame);
                match run_playable_arena_slice_showcase() {
                    Ok(report) => {
                        res.last_report = Some(report);
                        res.current_phase = SlicePhase::VictorySettled;
                        next_state.set(PlayableSliceState::VictorySettled);
                        res.last_error = None;
                    }
                    Err(err) => {
                        res.last_error = Some(err.to_string());
                    }
                }
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        dirty = true;
    }

    for _ in clarity_events.read() {
        if let Some(frame) = &mut res.active_frame {
            frame.toggle_clarity_mode();
            dirty = true;
        }
    }

    if dirty {
        res.revision = res.revision.saturating_add(1);
    }
}

fn sync_playable_slice_hud(
    mut res: ResMut<PlayableSliceResource>,
    mut phase_texts: Query<
        &mut Text,
        (
            With<PlayableSlicePhaseText>,
            Without<PlayableSliceMetricsText>,
        ),
    >,
    mut metrics_texts: Query<
        &mut Text,
        (
            With<PlayableSliceMetricsText>,
            Without<PlayableSlicePhaseText>,
        ),
    >,
) {
    if res.synced_revision == res.revision {
        return;
    }

    let phase_label = res.phase_label();
    let metrics_label = res.metrics_label();
    for mut text in &mut phase_texts {
        text.0.clone_from(&phase_label);
    }
    for mut text in &mut metrics_texts {
        text.0.clone_from(&metrics_label);
    }

    res.synced_revision = res.revision;
}
