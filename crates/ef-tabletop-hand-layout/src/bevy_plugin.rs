//! Opt-in Bevy `0.20.1` plugin driving `bevy_picking` pointer hover/drag observers
//! and `avian3d 0.8.0` card-slab colliders + deterministic spring-lift over
//! [`HandFanController`].

use avian3d::prelude::{Collider, RigidBody};
use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::math::{Quat, Vec3};
use bevy::picking::events::{PointerDragDrop, PointerDragStart, PointerOut, PointerOver};
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;

use crate::controller::HandFanController;
use crate::layout::{HandCardInput, HandFanLayout, TimingWindow, TurnContext, ViewportPoint};

/// Standard tabletop card slab width in meters (`63.5 mm`).
pub const CARD_SLAB_WIDTH: f32 = 0.0635;
/// Standard tabletop card slab thickness in meters (`2.5 mm`).
pub const CARD_SLAB_THICKNESS: f32 = 0.0025;
/// Standard tabletop card slab height in meters (`88.9 mm`).
pub const CARD_SLAB_HEIGHT: f32 = 0.0889;

/// ECS component linking a physical `avian3d` card slab to its [`HandCardInput`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct HandCardEntity {
    /// Logical card ID matching [`HandCardInput::card_id`].
    pub card_id: String,
    /// Cached card metadata used for playability & drag validation.
    pub card: HandCardInput,
}

/// Damped spring-lift state synchronized into `Transform` on `FixedUpdate`.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct HandCardSpringLift {
    /// Target vertical lift height in meters.
    pub target_lift_y: f32,
    /// Current vertical lift height in meters.
    pub current_lift_y: f32,
    /// Current vertical velocity in meters per second.
    pub velocity_y: f32,
    /// Base X/Z anchor from the computed hand-fan arc.
    pub anchor_xz: [f32; 2],
    /// Target tilt angle in radians.
    pub target_tilt_rad: f32,
    /// Spring stiffness coefficient.
    pub stiffness: f32,
    /// Spring damping coefficient.
    pub damping: f32,
    /// True while pointer hover is active.
    pub hovered: bool,
    /// True while pointer drag is active.
    pub dragged: bool,
}

impl Default for HandCardSpringLift {
    fn default() -> Self {
        Self {
            target_lift_y: 0.0,
            current_lift_y: 0.0,
            velocity_y: 0.0,
            anchor_xz: [0.0, 0.0],
            target_tilt_rad: 0.0,
            stiffness: 180.0,
            damping: 22.0,
            hovered: false,
            dragged: false,
        }
    }
}

impl HandCardSpringLift {
    /// Steps the damped harmonic spring oscillator safely using clamped `dt` and finite guards.
    pub fn step(&mut self, dt_secs: f32) {
        if !self.target_lift_y.is_finite() {
            self.target_lift_y = 0.0;
        }
        if !self.current_lift_y.is_finite() {
            self.current_lift_y = self.target_lift_y;
        }
        if !self.velocity_y.is_finite() {
            self.velocity_y = 0.0;
        }
        if !self.stiffness.is_finite() || self.stiffness < 0.0 {
            self.stiffness = 180.0;
        }
        if !self.damping.is_finite() || self.damping < 0.0 {
            self.damping = 22.0;
        }
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let dt = dt_secs.min(0.05);
        let disp = self.current_lift_y - self.target_lift_y;
        let accel = -self.stiffness * disp - self.damping * self.velocity_y;
        let next_vel = self.velocity_y + accel * dt;
        let next_lift = self.current_lift_y + next_vel * dt;
        if next_vel.is_finite() && next_lift.is_finite() {
            self.velocity_y = next_vel;
            self.current_lift_y = next_lift;
        } else {
            self.current_lift_y = self.target_lift_y;
            self.velocity_y = 0.0;
        }
        if (self.current_lift_y - self.target_lift_y).abs() < 1e-4 && self.velocity_y.abs() < 1e-3 {
            self.current_lift_y = self.target_lift_y;
            self.velocity_y = 0.0;
        }
    }
}

/// ECS message updating the hand cards and turn context for deterministic fan recomputation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct HandLayoutSyncEvent {
    /// Current cards in hand.
    pub hand: Vec<HandCardInput>,
    /// Optional card in the command zone anchor slot.
    pub command_zone_card: Option<HandCardInput>,
    /// Current turn/mana playability context.
    pub turn_context: TurnContext,
}

/// Bevy ECS resource wrapping [`HandFanController`] and active turn context.
#[derive(Resource, Debug, Clone)]
pub struct TabletopHandLayoutResource {
    /// Authoritative hand-fan controller.
    pub controller: HandFanController,
    /// Latest hand cards synced into the layout engine.
    pub hand: Vec<HandCardInput>,
    /// Optional command zone card.
    pub command_zone_card: Option<HandCardInput>,
    /// Active turn context for hover/drag legality checks.
    pub turn_context: TurnContext,
    /// Most recently computed deterministic layout.
    pub layout: Option<HandFanLayout>,
    /// World-space scale mapping `0..=10000` bps coordinates into meters.
    pub world_scale: f32,
    /// Last pointer-hover card ID observed via `bevy_picking`.
    pub last_hovered_card_id: Option<String>,
    /// Last pointer-drag card ID started via `bevy_picking`.
    pub last_dragged_card_id: Option<String>,
    /// Last drop outcome count for diagnostics.
    pub drop_events_count: u64,
    /// Total deterministic `FixedUpdate` ticks executed.
    pub fixed_ticks: u64,
}

impl Default for TabletopHandLayoutResource {
    fn default() -> Self {
        Self {
            controller: HandFanController::default(),
            hand: Vec::new(),
            command_zone_card: None,
            turn_context: TurnContext {
                timing_window: TimingWindow::SorceryMainEmptyStack,
                land_drops_remaining: 1,
                available_life: 40,
                mana_sources: Vec::new(),
            },
            layout: None,
            world_scale: 0.0002,
            last_hovered_card_id: None,
            last_dragged_card_id: None,
            drop_events_count: 0,
            fixed_ticks: 0,
        }
    }
}

impl TabletopHandLayoutResource {
    /// Recomputes `layout` using the controller and active turn context.
    pub fn recompute_layout(&mut self) {
        let layout = self.controller.compute_layout(
            &self.hand,
            self.command_zone_card.as_ref(),
            &self.turn_context,
        );
        self.layout = Some(layout);
    }

    /// Maps a `0..=10000` bps viewport coordinate into tabletop XZ coordinates.
    #[must_use]
    pub fn project_bps_xz(&self, p: ViewportPoint) -> [f32; 2] {
        let scale = if self.world_scale > 0.0 && self.world_scale.is_finite() {
            self.world_scale.min(100.0)
        } else {
            0.0002
        };
        let dx = p.x_bps.saturating_sub(5_000) as f32;
        let dy = p.y_bps.saturating_sub(8_000) as f32;
        [dx * scale, dy * scale]
    }
}

/// Spawns a physical `avian3d 0.8.0` kinematic card slab entity wired for `bevy_picking`.
pub fn spawn_hand_card_slab(commands: &mut Commands, card: HandCardInput) -> Entity {
    commands
        .spawn((
            HandCardEntity {
                card_id: card.card_id.clone(),
                card,
            },
            HandCardSpringLift::default(),
            RigidBody::Kinematic,
            Collider::cuboid(CARD_SLAB_WIDTH, CARD_SLAB_THICKNESS, CARD_SLAB_HEIGHT),
            Transform::default(),
        ))
        .id()
}

/// Bevy `0.20.1` plugin registering `bevy_picking` pointer hover/drag observers,
/// `avian3d 0.8.0` card-slab spring lift, and deterministic fan layout syncing.
#[derive(Debug, Default, Clone, Copy)]
pub struct TabletopHandLayoutBevyPlugin;

impl Plugin for TabletopHandLayoutBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<TabletopHandLayoutResource>()
        {
            app.insert_resource(TabletopHandLayoutResource {
                world_scale: 0.0002,
                ..Default::default()
            });
        }

        app.add_message::<HandLayoutSyncEvent>()
            .add_observer(on_hand_card_pointer_over)
            .add_observer(on_hand_card_pointer_out)
            .add_observer(on_hand_card_drag_start)
            .add_observer(on_hand_card_drag_drop)
            .add_systems(
                Update,
                (apply_hand_layout_sync_events, sync_hand_card_anchors).chain(),
            )
            .add_systems(FixedUpdate, step_hand_card_springs_fixed);
    }
}

fn on_hand_card_pointer_over(
    event: On<PointerOver>,
    mut cards: Query<(&HandCardEntity, &mut HandCardSpringLift)>,
    mut res: ResMut<TabletopHandLayoutResource>,
) {
    let Ok((card, mut spring)) = cards.get_mut(event.entity) else {
        return;
    };
    spring.hovered = true;
    if !spring.dragged {
        spring.target_lift_y = 0.045;
    }
    res.last_hovered_card_id = Some(card.card_id.clone());
    res.controller.set_hover(Some(card.card_id.clone()));
    res.recompute_layout();
}

fn on_hand_card_pointer_out(
    event: On<PointerOut>,
    mut cards: Query<(&HandCardEntity, &mut HandCardSpringLift)>,
    mut res: ResMut<TabletopHandLayoutResource>,
) {
    let Ok((card, mut spring)) = cards.get_mut(event.entity) else {
        return;
    };
    spring.hovered = false;
    if !spring.dragged {
        spring.target_lift_y = 0.0;
    }
    if res.last_hovered_card_id.as_deref() == Some(card.card_id.as_str()) {
        res.last_hovered_card_id = None;
        res.controller.set_hover(None);
        res.recompute_layout();
    }
}

fn on_hand_card_drag_start(
    event: On<PointerDragStart>,
    mut cards: Query<(&HandCardEntity, &mut HandCardSpringLift)>,
    mut res: ResMut<TabletopHandLayoutResource>,
) {
    let Ok((card, mut spring)) = cards.get_mut(event.entity) else {
        return;
    };
    let origin = ViewportPoint::clamped(5_000, 8_500);
    let res = &mut *res;
    if res
        .controller
        .begin_drag(&card.card, origin, &res.turn_context)
        .is_ok()
    {
        spring.dragged = true;
        spring.target_lift_y = 0.11;
        res.last_dragged_card_id = Some(card.card_id.clone());
    }
}

fn on_hand_card_drag_drop(
    event: On<PointerDragDrop>,
    mut cards: Query<(&HandCardEntity, &mut HandCardSpringLift)>,
    mut res: ResMut<TabletopHandLayoutResource>,
) {
    res.drop_events_count = res.drop_events_count.saturating_add(1);
    let Ok((card, mut spring)) = cards.get_mut(event.dropped) else {
        return;
    };
    let res = &mut *res;
    let _ = res.controller.release_drag(&card.card, &res.turn_context);
    spring.dragged = false;
    spring.target_lift_y = if spring.hovered { 0.045 } else { 0.0 };
    if res.last_dragged_card_id.as_deref() == Some(card.card_id.as_str()) {
        res.last_dragged_card_id = None;
    }
}

fn apply_hand_layout_sync_events(
    mut events: MessageReader<HandLayoutSyncEvent>,
    mut res: ResMut<TabletopHandLayoutResource>,
) {
    for event in events.read() {
        res.hand.clone_from(&event.hand);
        res.command_zone_card.clone_from(&event.command_zone_card);
        res.turn_context.clone_from(&event.turn_context);
        res.recompute_layout();
    }
}

fn sync_hand_card_anchors(
    res: Res<TabletopHandLayoutResource>,
    mut cards: Query<(&HandCardEntity, &mut HandCardSpringLift)>,
) {
    let Some(layout) = &res.layout else {
        return;
    };
    for (card, mut spring) in &mut cards {
        if let Some(entry) = layout
            .cards
            .iter()
            .find(|c| c.card_id == card.card_id)
            .or_else(|| {
                layout
                    .command_zone_slot
                    .as_ref()
                    .filter(|c| c.card_id == card.card_id)
            })
        {
            spring.anchor_xz = res.project_bps_xz(ViewportPoint::clamped(entry.x_bps, entry.y_bps));
            spring.target_tilt_rad = entry.angle_cdeg as f32 * 0.01 * std::f32::consts::PI / 180.0;
        }
    }
}

fn step_hand_card_springs_fixed(
    time: Res<Time<Fixed>>,
    mut res: ResMut<TabletopHandLayoutResource>,
    mut query: Query<(&mut HandCardSpringLift, &mut Transform)>,
) {
    let dt = time.delta_secs();
    res.fixed_ticks = res.fixed_ticks.saturating_add(1);
    for (mut spring, mut transform) in &mut query {
        spring.step(dt);
        let tilt = if spring.target_tilt_rad.is_finite() {
            spring.target_tilt_rad
        } else {
            0.0
        };
        let x = if spring.anchor_xz[0].is_finite() {
            spring.anchor_xz[0]
        } else {
            0.0
        };
        let z = if spring.anchor_xz[1].is_finite() {
            spring.anchor_xz[1]
        } else {
            0.0
        };
        transform.translation = Vec3::new(x, spring.current_lift_y, z);
        transform.rotation = Quat::from_rotation_z(tilt);
    }
}
