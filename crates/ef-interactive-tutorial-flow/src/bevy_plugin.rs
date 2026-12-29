//! Opt-in Bevy `0.20.1` plugin integrating [`InteractiveTutorialEngine`] with
//! `bevy_gizmos` pulsing spotlights and `bevy_picking` click/hover observers.

use bevy::app::{App, Plugin, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::event::EntityEvent;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, common_conditions::resource_exists};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::gizmos::gizmos::Gizmos;
use bevy::math::Vec3;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};

use crate::engine::InteractiveTutorialEngine;
use crate::types::{
    ArrowDirection, CoachMessage, HintTier, PlayerStepCommand, PulseHint, SpotlightHighlight,
    StepOutcome, TutorialChapterId,
};

/// World-space anchor binding a tutorial `target_widget_id` to a `bevy_gizmos` spotlight
/// and `bevy_picking` hover/click observers.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TutorialSpotlightAnchor {
    /// Widget identifier matching [`SpotlightHighlight::target_widget_id`].
    pub widget_id: String,
    /// Anchor position in world space for spotlight ring & arrow gizmos.
    pub world_pos: Vec3,
    /// Base spotlight ring radius in world units.
    pub radius: f32,
}

impl TutorialSpotlightAnchor {
    /// Constructs a new spotlight anchor, sanitizing non-finite coordinates and radius.
    #[must_use]
    pub fn new(widget_id: impl Into<String>, world_pos: Vec3, radius: f32) -> Self {
        let safe_world_pos = if world_pos.is_finite() {
            world_pos
        } else {
            Vec3::ZERO
        };
        let safe_radius = if radius.is_finite() {
            radius.clamp(0.05, 100.0)
        } else {
            0.05
        };
        Self {
            widget_id: widget_id.into(),
            world_pos: safe_world_pos,
            radius: safe_radius,
        }
    }
}

/// ECS message starting or replaying an unlocked tutorial chapter.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TutorialStartChapterEvent {
    /// Chapter to launch from step 0.
    pub chapter: TutorialChapterId,
}

/// ECS message submitting a player action into the active tutorial chapter.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TutorialSubmitCommandEvent {
    /// Player step command (land play, cast, hint, undo, etc.).
    pub command: PlayerStepCommand,
}

/// ECS message emitted when a spotlighted anchor entity is clicked via `bevy_picking`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TutorialSpotlightClickedEvent {
    /// Clicked widget identifier.
    pub widget_id: String,
    /// `true` if this widget matches the active tutorial spotlight directive.
    pub matched_active_spotlight: bool,
}

/// ECS message emitted when a tutorial chapter start or step command fails.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TutorialActionErrorEvent {
    /// Human-readable error message from [`TutorialError`](crate::TutorialError).
    pub message: String,
}

/// Bevy ECS resource wrapping [`InteractiveTutorialEngine`] and spotlight picking state.
#[derive(Resource, Debug, Clone)]
pub struct InteractiveTutorialState {
    /// Authoritative 5-chapter onboarding engine.
    pub engine: InteractiveTutorialEngine,
    /// Currently active spotlight directive, if a chapter is in progress.
    pub active_spotlight: Option<SpotlightHighlight>,
    /// Currently active coach prompt (or mistake recovery prompt).
    pub active_prompt: Option<CoachMessage>,
    /// Last outcome returned from submitting a player command.
    pub last_outcome: Option<StepOutcome>,
    /// Widget ID currently hovered via `bevy_picking`.
    pub hovered_widget_id: Option<String>,
    /// Widget ID most recently clicked via `bevy_picking`.
    pub last_clicked_widget_id: Option<String>,
    /// Active adaptive hint escalation tier.
    pub hint_tier: HintTier,
    /// Last error encountered, if any.
    pub last_error: Option<String>,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
    /// Elapsed animation phase (radians) for pulsing spotlight gizmos.
    pub pulse_phase_rad: f32,
}

impl Default for InteractiveTutorialState {
    fn default() -> Self {
        let engine = InteractiveTutorialEngine::new();
        let active_spotlight = engine.current_spotlight();
        let active_prompt = engine.current_prompt();
        let hint_tier = engine.current_hint_tier();
        Self {
            engine,
            active_spotlight,
            active_prompt,
            last_outcome: None,
            hovered_widget_id: None,
            last_clicked_widget_id: None,
            hint_tier,
            last_error: None,
            update_ticks: 0,
            pulse_phase_rad: 0.0,
        }
    }
}

impl InteractiveTutorialState {
    fn sync_derived(&mut self) {
        self.active_spotlight = self.engine.current_spotlight();
        self.active_prompt = self.engine.current_prompt();
        self.hint_tier = self.engine.current_hint_tier();
    }
}

/// Bevy `0.20.1` plugin integrating [`InteractiveTutorialEngine`] with `bevy_gizmos`
/// spotlight rings/arrows and `bevy_picking` observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct InteractiveTutorialBevyPlugin;

impl Plugin for InteractiveTutorialBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InteractiveTutorialState>()
            .add_message::<TutorialStartChapterEvent>()
            .add_message::<TutorialSubmitCommandEvent>()
            .add_message::<TutorialSpotlightClickedEvent>()
            .add_message::<TutorialActionErrorEvent>()
            .add_observer(on_spotlight_pointer_over)
            .add_observer(on_spotlight_pointer_out)
            .add_observer(on_spotlight_pointer_click)
            .add_systems(Update, process_tutorial_events)
            .add_systems(
                Update,
                draw_tutorial_spotlight_gizmos
                    .after(process_tutorial_events)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
    }
}

fn on_spotlight_pointer_over(
    trigger: On<PointerOver>,
    anchors: Query<&TutorialSpotlightAnchor>,
    mut state: ResMut<InteractiveTutorialState>,
) {
    if let Ok(anchor) = anchors.get(trigger.event_target()) {
        state.hovered_widget_id = Some(anchor.widget_id.clone());
    }
}

fn on_spotlight_pointer_out(
    trigger: On<PointerOut>,
    anchors: Query<&TutorialSpotlightAnchor>,
    mut state: ResMut<InteractiveTutorialState>,
) {
    if let Ok(anchor) = anchors.get(trigger.event_target())
        && state.hovered_widget_id.as_deref() == Some(anchor.widget_id.as_str())
    {
        state.hovered_widget_id = None;
    }
}

fn on_spotlight_pointer_click(
    trigger: On<PointerClick>,
    anchors: Query<&TutorialSpotlightAnchor>,
    mut state: ResMut<InteractiveTutorialState>,
    mut clicked_out: MessageWriter<TutorialSpotlightClickedEvent>,
) {
    if let Ok(anchor) = anchors.get(trigger.event_target()) {
        let matched = state
            .active_spotlight
            .as_ref()
            .is_some_and(|s| s.target_widget_id == anchor.widget_id);
        state.last_clicked_widget_id = Some(anchor.widget_id.clone());
        clicked_out.write(TutorialSpotlightClickedEvent {
            widget_id: anchor.widget_id.clone(),
            matched_active_spotlight: matched,
        });
    }
}

fn process_tutorial_events(
    mut state: ResMut<InteractiveTutorialState>,
    mut starts: MessageReader<TutorialStartChapterEvent>,
    mut commands: MessageReader<TutorialSubmitCommandEvent>,
    mut errors: MessageWriter<TutorialActionErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let base_phase = if state.pulse_phase_rad.is_finite() {
        state.pulse_phase_rad
    } else {
        0.0
    };
    state.pulse_phase_rad = (base_phase + 0.12).rem_euclid(std::f32::consts::TAU);

    for ev in starts.read() {
        match state.engine.start_chapter(ev.chapter) {
            Ok(_) => {
                state.last_error = None;
                state.last_outcome = None;
                state.sync_derived();
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(TutorialActionErrorEvent { message });
            }
        }
    }

    for ev in commands.read() {
        match state.engine.submit_command(ev.command.clone()) {
            Ok(outcome) => {
                state.last_error = None;
                state.last_outcome = Some(outcome);
                state.sync_derived();
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(TutorialActionErrorEvent { message });
            }
        }
    }
}

fn spotlight_color_and_pulse(pulse_hint: PulseHint, phase_rad: f32) -> (Color, f32) {
    let wave = 0.5 + 0.5 * phase_rad.sin();
    match pulse_hint {
        PulseHint::Gentle => (Color::srgb(0.45, 0.78, 1.0), 1.0 + 0.08 * wave),
        PulseHint::Attention => (Color::srgb(1.0, 0.85, 0.30), 1.0 + 0.15 * wave),
        PulseHint::ExactClick => (Color::srgb(0.30, 1.0, 0.55), 1.0 + 0.22 * wave),
        PulseHint::Recovery => (Color::srgb(1.0, 0.38, 0.32), 1.0 + 0.28 * wave),
    }
}

fn arrow_offset(direction: ArrowDirection, radius: f32) -> Vec3 {
    let dist = radius * 1.65;
    match direction {
        ArrowDirection::Up => Vec3::new(0.0, 0.0, -dist),
        ArrowDirection::Down => Vec3::new(0.0, 0.0, dist),
        ArrowDirection::Left => Vec3::new(-dist, 0.0, 0.0),
        ArrowDirection::Right => Vec3::new(dist, 0.0, 0.0),
        ArrowDirection::Center => Vec3::new(0.0, radius * 1.4, 0.0),
    }
}

fn draw_tutorial_spotlight_gizmos(
    state: Res<InteractiveTutorialState>,
    anchors: Query<&TutorialSpotlightAnchor>,
    mut gizmos: Gizmos,
) {
    let Some(spotlight) = &state.active_spotlight else {
        return;
    };
    let (color, scale) = spotlight_color_and_pulse(spotlight.pulse_hint, state.pulse_phase_rad);

    for anchor in &anchors {
        if anchor.widget_id != spotlight.target_widget_id {
            continue;
        }
        if !anchor.world_pos.is_finite() || !anchor.radius.is_finite() {
            continue;
        }
        let radius = (anchor.radius.clamp(0.05, 100.0)) * scale;
        if !radius.is_finite() {
            continue;
        }
        gizmos.sphere(anchor.world_pos, radius * 0.15, color);
        let arrow_start = anchor.world_pos + arrow_offset(spotlight.arrow_direction, radius);
        if arrow_start.is_finite() {
            gizmos.arrow(arrow_start, anchor.world_pos, color);
        }
    }
}
