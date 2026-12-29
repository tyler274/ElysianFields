//! Opt-in Bevy `0.20.1` plugin driving `bevy_ui` phase banners, `bevy_animation`-backed
//! card-flip easing, and deterministic `FixedUpdate` clock progression over
//! [`TurnPhaseCinemaState`].

use bevy::animation::AnimationPlayer;
use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::math::Quat;
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;
use bevy::ui::{BackgroundColor, Display, Node, Val};

use crate::banner::{BannerKind, BannerVisualState};
use crate::flight::{BPS_SCALE, FlightKind, ease_out_cubic_bps};
use crate::phase_rail::{PhaseRailStep, SeatId};
use crate::state::{CinemaTickReport, TurnPhaseCinemaState};

/// ECS message enqueueing a [`BannerKind`] on the phase cinema queue.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CinemaEnqueueBannerEvent {
    /// Banner payload to enqueue.
    pub kind: BannerKind,
}

/// ECS message advancing the active phase rail step.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CinemaAdvancePhaseEvent {
    /// Target step to display as active on the phase rail.
    pub next_step: PhaseRailStep,
    /// Optional updated priority seat.
    pub priority_seat: Option<SeatId>,
}

/// ECS message toggling `reduced_motion` (`0 ms` instant banner/flight skips).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CinemaReducedMotionEvent {
    /// When `true`, banners and flights complete in `0 ms`.
    pub enabled: bool,
}

/// ECS message spawning a deterministic card-flight tween and flip animation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CinemaSpawnFlightEvent {
    /// Card instance identifier.
    pub card_id: String,
    /// Display name for telemetry/accessibility.
    pub card_name: String,
    /// Owning player seat.
    pub owner_seat: SeatId,
    /// Trajectory kind (`LibraryToHand`, `HandToStack`, etc.).
    pub kind: FlightKind,
    /// Optional duration override in milliseconds (`None` uses default).
    pub duration_ms: Option<u64>,
}

/// Marker and state component for the `bevy_ui` phase banner overlay node.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CinemaBannerUiNode {
    /// Active banner headline text, if visible.
    pub headline: String,
    /// Active banner subtitle text, if visible.
    pub subtitle: String,
    /// Visual state of the active banner.
    pub visual_state: BannerVisualState,
    /// Current opacity mapped to `0..=10_000` bps.
    pub opacity_bps: u32,
    /// Current scale mapped to `0..=10_000` bps.
    pub scale_bps: u32,
}

/// ECS component attached to an active flying card entity.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CinemaCardFlightEntity {
    /// Tween identifier inside [`crate::flight::FlightAndPopoutTrack`].
    pub flight_id: u64,
    /// Logical card ID.
    pub card_id: String,
}

/// ECS component driving smooth `ease_out_cubic_bps` card-flip rotation alongside
/// an optional Bevy [`AnimationPlayer`].
#[derive(Component, Debug, Clone, PartialEq)]
pub struct CinemaCardFlipAnimation {
    /// Total duration of the flip in milliseconds.
    pub duration_ms: u64,
    /// Elapsed milliseconds.
    pub elapsed_ms: u64,
    /// Target face-up state (`true` = `0 rad`, `false` = `PI rad`).
    pub face_up: bool,
    /// Current interpolated Y rotation in radians.
    pub angle_rad: f32,
    /// Whether an [`AnimationPlayer`] component is attached to this entity.
    pub animation_player_attached: bool,
}

impl CinemaCardFlipAnimation {
    /// Creates a new flip animation starting from the opposite face.
    #[must_use]
    pub fn new(face_up: bool, duration_ms: u64) -> Self {
        let initial_angle = if face_up { std::f32::consts::PI } else { 0.0 };
        Self {
            duration_ms,
            elapsed_ms: 0,
            face_up,
            angle_rad: initial_angle,
            animation_player_attached: false,
        }
    }

    /// Triggers a flip to the target face orientation.
    pub fn flip_to(&mut self, face_up: bool, reduced_motion: bool) {
        self.face_up = face_up;
        self.elapsed_ms = 0;
        if reduced_motion || self.duration_ms == 0 {
            self.angle_rad = if face_up { 0.0 } else { std::f32::consts::PI };
            self.elapsed_ms = self.duration_ms;
        }
    }
}

/// Bevy ECS resource wrapping [`TurnPhaseCinemaState`] and latest tick report.
#[derive(Resource, Debug, Clone)]
pub struct TurnPhaseCinemaResource {
    /// Authoritative deterministic cinema state machine.
    pub state: TurnPhaseCinemaState,
    /// Most recent report returned by [`TurnPhaseCinemaState::advance_clock_ms`].
    pub last_report: Option<CinemaTickReport>,
    /// Total deterministic `FixedUpdate` ticks executed.
    pub fixed_ticks: u64,
    /// Active `bevy_ui` banner entity, if spawned.
    pub banner_entity_spawned: bool,
}

impl Default for TurnPhaseCinemaResource {
    fn default() -> Self {
        Self {
            state: TurnPhaseCinemaState::new(1, 0, 0, PhaseRailStep::Main1, false),
            last_report: None,
            fixed_ticks: 0,
            banner_entity_spawned: false,
        }
    }
}

/// Bevy `0.20.1` plugin integrating `bevy_ui` phase banners, `bevy_animation` card flips,
/// and deterministic `FixedUpdate` progression for turn/phase cinema UX.
#[derive(Debug, Default, Clone, Copy)]
pub struct TurnPhaseCinemaBevyPlugin;

impl Plugin for TurnPhaseCinemaBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<TurnPhaseCinemaResource>() {
            app.init_resource::<TurnPhaseCinemaResource>();
        }

        app.add_message::<CinemaEnqueueBannerEvent>()
            .add_message::<CinemaAdvancePhaseEvent>()
            .add_message::<CinemaReducedMotionEvent>()
            .add_message::<CinemaSpawnFlightEvent>()
            .add_systems(
                Update,
                (
                    ensure_banner_ui_node,
                    apply_reduced_motion_events,
                    apply_enqueue_banner_events,
                    apply_advance_phase_events,
                    apply_spawn_flight_events,
                    sync_banner_ui_node,
                    sync_card_flip_transforms,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                (advance_cinema_clock_fixed, advance_card_flips_fixed),
            );
    }
}

fn ensure_banner_ui_node(mut commands: Commands, mut cinema: ResMut<TurnPhaseCinemaResource>) {
    if cinema.banner_entity_spawned {
        return;
    }
    commands.spawn((
        CinemaBannerUiNode {
            headline: String::new(),
            subtitle: String::new(),
            visual_state: BannerVisualState::Completed,
            opacity_bps: 0,
            scale_bps: BPS_SCALE,
        },
        Node {
            display: Display::None,
            width: Val::Percent(100.0),
            height: Val::Px(84.0),
            ..Default::default()
        },
        BackgroundColor(Color::NONE),
    ));
    cinema.banner_entity_spawned = true;
}

fn apply_reduced_motion_events(
    mut events: MessageReader<CinemaReducedMotionEvent>,
    mut cinema: ResMut<TurnPhaseCinemaResource>,
    mut flips: Query<&mut CinemaCardFlipAnimation>,
) {
    for event in events.read() {
        cinema.state.set_reduced_motion(event.enabled);
        if event.enabled {
            for mut flip in &mut flips {
                let face_up = flip.face_up;
                flip.flip_to(face_up, true);
            }
        }
    }
}

fn apply_enqueue_banner_events(
    mut events: MessageReader<CinemaEnqueueBannerEvent>,
    mut cinema: ResMut<TurnPhaseCinemaResource>,
) {
    for event in events.read() {
        let _id = cinema.state.banners.enqueue(event.kind.clone());
    }
}

fn apply_advance_phase_events(
    mut events: MessageReader<CinemaAdvancePhaseEvent>,
    mut cinema: ResMut<TurnPhaseCinemaResource>,
) {
    for event in events.read() {
        cinema.state.phase_rail.active_step = event.next_step;
        if let Some(priority_seat) = event.priority_seat {
            cinema.state.phase_rail.priority_seat = priority_seat;
        }
    }
}

fn apply_spawn_flight_events(
    mut events: MessageReader<CinemaSpawnFlightEvent>,
    mut cinema: ResMut<TurnPhaseCinemaResource>,
    mut commands: Commands,
) {
    for event in events.read() {
        let duration = event
            .duration_ms
            .unwrap_or_else(|| event.kind.default_duration_ms());
        let flight_id = cinema.state.motion.spawn_flight(
            event.card_id.clone(),
            event.card_name.clone(),
            event.owner_seat,
            event.kind,
        );
        commands.spawn((
            CinemaCardFlightEntity {
                flight_id,
                card_id: event.card_id.clone(),
            },
            CinemaCardFlipAnimation::new(true, duration.max(180)),
            Transform::default(),
        ));
    }
}

const MAX_FRAME_DELTA_MS: f32 = 60_000.0;

fn advance_cinema_clock_fixed(time: Res<Time<Fixed>>, mut cinema: ResMut<TurnPhaseCinemaResource>) {
    let dt_secs = time.delta_secs();
    let dt_ms = if dt_secs.is_finite() && dt_secs > 0.0 {
        (dt_secs * 1000.0).clamp(0.0, MAX_FRAME_DELTA_MS).round() as u64
    } else {
        0
    };
    cinema.fixed_ticks = cinema.fixed_ticks.saturating_add(1);
    if dt_ms > 0 {
        let report = cinema.state.advance_clock_ms(dt_ms);
        cinema.last_report = Some(report);
    }
}

fn advance_card_flips_fixed(
    time: Res<Time<Fixed>>,
    cinema: Res<TurnPhaseCinemaResource>,
    mut flips: Query<(&mut CinemaCardFlipAnimation, Option<&AnimationPlayer>)>,
) {
    let dt_secs = time.delta_secs();
    let dt_ms = if dt_secs.is_finite() && dt_secs > 0.0 {
        (dt_secs * 1000.0).clamp(0.0, MAX_FRAME_DELTA_MS).round() as u64
    } else {
        0
    };

    for (mut flip, anim_player) in &mut flips {
        flip.animation_player_attached = anim_player.is_some();
        if cinema.state.reduced_motion || flip.duration_ms == 0 {
            flip.angle_rad = if flip.face_up {
                0.0
            } else {
                std::f32::consts::PI
            };
            flip.elapsed_ms = flip.duration_ms;
            continue;
        }
        if dt_ms == 0 || flip.elapsed_ms >= flip.duration_ms {
            continue;
        }
        flip.elapsed_ms = flip.elapsed_ms.saturating_add(dt_ms).min(flip.duration_ms);
        let t_bps = ((u128::from(flip.elapsed_ms) * u128::from(BPS_SCALE))
            / u128::from(flip.duration_ms)) as u32;
        let eased = ease_out_cubic_bps(t_bps) as f32 / BPS_SCALE as f32;
        let (start_angle, end_angle) = if flip.face_up {
            (std::f32::consts::PI, 0.0)
        } else {
            (0.0, std::f32::consts::PI)
        };
        flip.angle_rad = start_angle + (end_angle - start_angle) * eased;
    }
}

fn sync_banner_ui_node(
    cinema: Res<TurnPhaseCinemaResource>,
    mut nodes: Query<(&mut CinemaBannerUiNode, &mut Node, &mut BackgroundColor)>,
) {
    for (mut ui_state, mut node, mut bg) in &mut nodes {
        if let Some(active) = &cinema.state.banners.active {
            ui_state.headline.clone_from(&active.headline);
            ui_state.subtitle.clone_from(&active.subtitle);
            ui_state.visual_state = active.state;
            ui_state.opacity_bps = active.opacity_bps;
            ui_state.scale_bps = active.scale_bps;

            let alpha = (active.opacity_bps as f32 / BPS_SCALE as f32).clamp(0.0, 1.0);
            node.display = Display::Flex;
            *bg = BackgroundColor(Color::srgba(0.08, 0.09, 0.14, alpha * 0.85));
        } else {
            ui_state.headline.clear();
            ui_state.subtitle.clear();
            ui_state.visual_state = BannerVisualState::Completed;
            ui_state.opacity_bps = 0;
            ui_state.scale_bps = BPS_SCALE;
            node.display = Display::None;
            *bg = BackgroundColor(Color::NONE);
        }
    }
}

fn sync_card_flip_transforms(mut query: Query<(&CinemaCardFlipAnimation, &mut Transform)>) {
    for (flip, mut transform) in &mut query {
        transform.rotation = Quat::from_rotation_y(flip.angle_rad);
    }
}
