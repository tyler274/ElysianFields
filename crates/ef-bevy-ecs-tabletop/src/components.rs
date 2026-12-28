//! Idiomatic Bevy 0.20.1 ECS components, tags, and Avian 0.8.0 card physics state.

use std::f32::consts::FRAC_PI_2;
use std::fmt;

use avian3d::prelude::{Collider, RigidBody};
use bevy::a11y::AccessibilityNode;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::system::Commands;
use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use ef_commander_live_session::CardView;
use ef_mtg_rules::{ObjectId, PlayerId, TapState as RulesTapState, ZoneKind};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Standard physical card width in meters (63 mm).
pub const CARD_WIDTH: f32 = 0.063;
/// Standard physical card height in meters (88 mm).
pub const CARD_HEIGHT: f32 = 0.088;
/// Thin physical card slab thickness in meters (0.5 mm).
pub const CARD_THICKNESS: f32 = 0.0005;
/// Default vertical lift applied when hovering a card above its slot (meters).
pub const DEFAULT_HOVER_LIFT: f32 = 0.045;
/// Default downward velocity impulse applied when slamming a card onto the tabletop (m/s).
pub const DEFAULT_SLAM_IMPULSE: f32 = -0.35;
/// Default harmonic spring stiffness driving card vertical lift/settle.
pub const DEFAULT_SPRING_STIFFNESS: f32 = 180.0;
/// Default harmonic spring damping ratio coefficient.
pub const DEFAULT_SPRING_DAMPING: f32 = 24.0;
/// Maximum delta time accepted per spring integration tick (seconds).
pub const MAX_PHYSICS_DT: f32 = 0.05;

/// Errors emitted by tabletop ECS operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TabletopError {
    /// Attempted to drop a targeting arrow onto an entity without [`TargetableTag`].
    #[error("entity {target:?} is not a legal target")]
    IllegalTarget {
        /// Entity rejected as a drop target.
        target: Entity,
    },
    /// Supplied entity lacked an expected [`CardEntity`] component.
    #[error("entity {entity:?} is not a tabletop card entity")]
    MissingCardEntity {
        /// Entity missing [`CardEntity`].
        entity: Entity,
    },
}

/// Logical tabletop zone mirrored directly from [`ef_mtg_rules::ZoneKind`] (Ante excluded).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardZone {
    /// Player's library.
    Library,
    /// Player's hand.
    Hand,
    /// Shared battlefield zone.
    #[default]
    Battlefield,
    /// Player's graveyard.
    Graveyard,
    /// Shared LIFO stack zone.
    Stack,
    /// Shared exile zone.
    Exile,
    /// Shared command zone.
    Command,
}

impl CardZone {
    /// Human-readable label for accessibility and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Hand => "hand",
            Self::Battlefield => "battlefield",
            Self::Graveyard => "graveyard",
            Self::Stack => "stack",
            Self::Exile => "exile",
            Self::Command => "command zone",
        }
    }

    /// Converts this zone into the corresponding [`ef_mtg_rules::ZoneKind`].
    #[must_use]
    pub const fn to_zone_kind(self) -> ZoneKind {
        match self {
            Self::Library => ZoneKind::Library,
            Self::Hand => ZoneKind::Hand,
            Self::Battlefield => ZoneKind::Battlefield,
            Self::Graveyard => ZoneKind::Graveyard,
            Self::Stack => ZoneKind::Stack,
            Self::Exile => ZoneKind::Exile,
            Self::Command => ZoneKind::Command,
        }
    }

    /// Converts an [`ef_mtg_rules::ZoneKind`] into this component zone enum.
    #[must_use]
    pub const fn from_zone_kind(kind: ZoneKind) -> Self {
        match kind {
            ZoneKind::Library => Self::Library,
            ZoneKind::Hand => Self::Hand,
            ZoneKind::Battlefield => Self::Battlefield,
            ZoneKind::Graveyard => Self::Graveyard,
            ZoneKind::Stack => Self::Stack,
            ZoneKind::Exile => Self::Exile,
            ZoneKind::Command => Self::Command,
        }
    }
}

impl fmt::Display for CardZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl From<ZoneKind> for CardZone {
    fn from(value: ZoneKind) -> Self {
        Self::from_zone_kind(value)
    }
}

impl From<CardZone> for ZoneKind {
    fn from(value: CardZone) -> Self {
        value.to_zone_kind()
    }
}

/// Core identity component attached to every card entity in the Bevy ECS world.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardEntity {
    /// Rules-engine object identifier (`ObjectId`).
    pub object_id: ObjectId,
    /// Canonical Oracle card name displayed to players and screen readers.
    pub oracle_name: String,
    /// Controlling or owning player seat.
    pub seat: PlayerId,
    /// Current logical game zone.
    pub zone: CardZone,
}

impl CardEntity {
    /// Constructs a new [`CardEntity`] component.
    #[must_use]
    pub fn new(
        object_id: ObjectId,
        oracle_name: impl Into<String>,
        seat: PlayerId,
        zone: CardZone,
    ) -> Self {
        Self {
            object_id,
            oracle_name: oracle_name.into(),
            seat,
            zone,
        }
    }

    /// Builds a [`CardEntity`] from a redacted [`ef_commander_live_session::CardView`].
    #[must_use]
    pub fn from_card_view(view: &CardView, zone: CardZone) -> Self {
        Self {
            object_id: view.object_id,
            oracle_name: view.name.clone(),
            seat: view.controller,
            zone,
        }
    }

    /// Transitions this card to a new logical zone.
    pub fn move_to_zone(&mut self, zone: CardZone) {
        self.zone = zone;
    }
}

/// Tapped/untapped ECS orientation component aligned with [`ef_mtg_rules::TapState`].
#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TapState {
    /// Upright (`0 deg` rotation about the vertical Y axis).
    #[default]
    Untapped,
    /// Tapped (`-90 deg` rotation about the vertical Y axis).
    Tapped,
}

impl TapState {
    /// Toggles between [`Self::Untapped`] and [`Self::Tapped`].
    pub fn toggle(&mut self) -> Self {
        *self = match *self {
            Self::Untapped => Self::Tapped,
            Self::Tapped => Self::Untapped,
        };
        *self
    }

    /// Returns `true` if the card is currently tapped.
    #[must_use]
    pub const fn is_tapped(self) -> bool {
        matches!(self, Self::Tapped)
    }

    /// Canonical Y-axis rotation in radians (`0.0` untapped, `-pi/2` tapped).
    #[must_use]
    pub const fn target_yaw_radians(self) -> f32 {
        match self {
            Self::Untapped => 0.0,
            Self::Tapped => -FRAC_PI_2,
        }
    }

    /// Target quaternion orientation for this tap state.
    #[must_use]
    pub fn target_rotation(self) -> Quat {
        Quat::from_rotation_y(self.target_yaw_radians())
    }
}

impl From<RulesTapState> for TapState {
    fn from(value: RulesTapState) -> Self {
        match value {
            RulesTapState::Untapped => Self::Untapped,
            RulesTapState::Tapped => Self::Tapped,
        }
    }
}

impl From<TapState> for RulesTapState {
    fn from(value: TapState) -> Self {
        match value {
            TapState::Untapped => Self::Untapped,
            TapState::Tapped => Self::Tapped,
        }
    }
}

/// Pointer hover/drag interaction state for a tabletop card entity.
#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardHoverState {
    /// No pointer is currently over or dragging this card.
    #[default]
    Idle,
    /// A pointer is hovering over this card.
    Hovered,
    /// This card is actively being dragged.
    Dragged,
}

/// Selection and inspection focus state for a tabletop card entity.
#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardFocusState {
    /// Not focused or inspected.
    #[default]
    Unfocused,
    /// Selected as the active keyboard/pointer focus card.
    Focused,
    /// Expanded into full inspection preview.
    Inspected,
}

/// Marker tag identifying a permanent or card capable of producing mana.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ManaSourceTag;

/// Marker tag identifying an entity that is currently a legal target for interaction or spells.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TargetableTag;

/// Marker tag identifying a player's Commander card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommanderTag;

/// Component attached to a card currently aiming or dragging a targeting interaction.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TargetingSource {
    /// Currently locked target entity, when dropped or snapped onto a legal target.
    pub target_entity: Option<Entity>,
    /// Latest world-space pointer position while aiming.
    pub pointer_position: Option<Vec3>,
}

impl TargetingSource {
    /// Creates an active targeting source with an optional initial pointer coordinate.
    #[must_use]
    pub const fn new(pointer_position: Option<Vec3>) -> Self {
        Self {
            target_entity: None,
            pointer_position,
        }
    }
}

/// Logical layout slot anchor describing where a card rests on the tabletop.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TabletopCardSlot {
    /// Zone this slot belongs to.
    pub zone: CardZone,
    /// Seat owning this slot.
    pub seat: PlayerId,
    /// Deterministic slot order index within the zone.
    pub slot_index: usize,
    /// Resting world-space position before hover lift or slam displacement.
    pub rest_position: Vec3,
}

impl TabletopCardSlot {
    /// Creates a new tabletop slot anchor.
    #[must_use]
    pub fn new(zone: CardZone, seat: PlayerId, slot_index: usize, rest_position: Vec3) -> Self {
        let safe_pos = if rest_position.is_finite() {
            rest_position
        } else {
            Vec3::ZERO
        };
        Self {
            zone,
            seat,
            slot_index,
            rest_position: safe_pos,
        }
    }
}

/// Spring-hover physics state paired with Avian 0.8.0 [`RigidBody`] and [`Collider`].
///
/// Drives smooth card lift, hover settle, and slam recoil in headless Bevy apps
/// without requiring GPU rendering.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TabletopCardPhysics {
    /// Resting Y height when idle on the playmat.
    pub rest_height: f32,
    /// Extra Y offset applied when hovered or dragged.
    pub hover_lift: f32,
    /// Current vertical center height tracked by the damped spring.
    pub current_height: f32,
    /// Desired vertical center height (e.g., `rest_height` or `rest_height + hover_lift`).
    pub target_height: f32,
    /// Current vertical velocity (m/s) for spring integration and slam recoil.
    pub vertical_velocity: f32,
    /// Spring stiffness constant (`k`).
    pub spring_stiffness: f32,
    /// Spring damping constant (`c`).
    pub spring_damping: f32,
    /// Target rotation quaternion synchronized with [`TapState`].
    pub target_rotation: Quat,
}

impl Default for TabletopCardPhysics {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl TabletopCardPhysics {
    /// Creates a resting physics controller at `rest_height`.
    #[must_use]
    pub fn new(rest_height: f32) -> Self {
        let safe_height = if rest_height.is_finite() {
            rest_height
        } else {
            0.0
        };
        Self {
            rest_height: safe_height,
            hover_lift: DEFAULT_HOVER_LIFT,
            current_height: safe_height,
            target_height: safe_height,
            vertical_velocity: 0.0,
            spring_stiffness: DEFAULT_SPRING_STIFFNESS,
            spring_damping: DEFAULT_SPRING_DAMPING,
            target_rotation: Quat::IDENTITY,
        }
    }

    /// Sets the target height to `rest_height + hover_lift`.
    pub fn request_lift(&mut self) {
        self.target_height = self.rest_height + self.hover_lift;
    }

    /// Sets the target height to `rest_height + 1.6 * hover_lift` while actively dragged.
    pub fn request_drag_lift(&mut self) {
        self.target_height = self.rest_height + self.hover_lift * 1.6;
    }

    /// Returns the target height to `rest_height`.
    pub fn request_rest(&mut self) {
        self.target_height = self.rest_height;
    }

    /// Triggers a downward tabletop slam impulse and restores target height to `rest_height`.
    pub fn trigger_slam(&mut self) {
        self.target_height = self.rest_height;
        self.vertical_velocity = DEFAULT_SLAM_IMPULSE;
    }

    /// Advances the spring-damper height solver by one clamped timestep.
    ///
    /// Clamps non-positive or non-finite deltas, sanitizes non-finite physics state,
    /// and prevents tunneling below `rest_height - 0.01`.
    pub fn step(&mut self, raw_dt: f32) {
        if !self.rest_height.is_finite() {
            self.rest_height = 0.0;
        }
        if !self.hover_lift.is_finite() {
            self.hover_lift = DEFAULT_HOVER_LIFT;
        }
        if !self.target_height.is_finite() {
            self.target_height = self.rest_height;
        }
        if !self.current_height.is_finite() {
            self.current_height = self.target_height;
        }
        if !self.vertical_velocity.is_finite() {
            self.vertical_velocity = 0.0;
        }
        if !self.spring_stiffness.is_finite() || self.spring_stiffness < 0.0 {
            self.spring_stiffness = DEFAULT_SPRING_STIFFNESS;
        }
        if !self.spring_damping.is_finite() || self.spring_damping < 0.0 {
            self.spring_damping = DEFAULT_SPRING_DAMPING;
        }
        if !raw_dt.is_finite() || raw_dt <= 0.0 {
            return;
        }
        let dt = raw_dt.min(MAX_PHYSICS_DT);
        let displacement = self.current_height - self.target_height;
        let accel =
            -self.spring_stiffness * displacement - self.spring_damping * self.vertical_velocity;
        let next_velocity = self.vertical_velocity + accel * dt;
        let next_height = self.current_height + next_velocity * dt;
        if !next_velocity.is_finite() || !next_height.is_finite() {
            self.vertical_velocity = 0.0;
            self.current_height = self.target_height;
            return;
        }
        self.vertical_velocity = next_velocity;
        self.current_height = next_height;

        let floor = self.rest_height - 0.01;
        if self.current_height < floor {
            self.current_height = floor;
            if self.vertical_velocity < 0.0 {
                self.vertical_velocity = -self.vertical_velocity * 0.2;
            }
        }

        if (self.current_height - self.target_height).abs() < 1e-4
            && self.vertical_velocity.abs() < 1e-4
        {
            self.current_height = self.target_height;
            self.vertical_velocity = 0.0;
        }
    }
}

/// ECS entity representing a single Bezier targeting arc from `source` to `target` or pointer.
///
/// Exactly one canonical arc entity should exist per `source` entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TargetingArcEntity {
    /// Card entity originating the targeting arc.
    pub source: Entity,
    /// Optional locked target entity.
    pub target: Option<Entity>,
    /// World-space start endpoint of the curve.
    pub start: Vec3,
    /// World-space end endpoint of the curve.
    pub end: Vec3,
    /// Mid-curve arch elevation above the chord midpoint (meters).
    pub apex_height: f32,
    /// Number of sampled polyline points generated for gizmo/GPU rendering.
    pub sample_count: usize,
    /// RGBA color hint forwarded to `bevy_gizmos` or ribbon shaders.
    pub color_hint: [f32; 4],
}

impl TargetingArcEntity {
    /// Creates a new targeting arc descriptor.
    #[must_use]
    pub fn new(
        source: Entity,
        target: Option<Entity>,
        start: Vec3,
        end: Vec3,
        apex_height: f32,
        sample_count: usize,
    ) -> Self {
        Self {
            source,
            target,
            start: finite_or_zero(start),
            end: finite_or_zero(end),
            apex_height: if apex_height.is_finite() {
                apex_height
            } else {
                0.0
            },
            sample_count: sample_count.min(crate::arc::MAX_ARC_SAMPLES),
            color_hint: [0.98, 0.72, 0.22, 1.0],
        }
    }
}

/// Spawns a complete tabletop card entity with Avian 0.8.0 kinematic rigid body,
/// cuboid slab collider, interaction components, and an initial AccessKit node.
pub fn spawn_tabletop_card(
    commands: &mut Commands,
    card: CardEntity,
    slot: TabletopCardSlot,
    tap_state: TapState,
) -> Entity {
    let mut physics = TabletopCardPhysics::new(slot.rest_position.y);
    physics.target_rotation = tap_state.target_rotation();

    let transform = Transform {
        translation: slot.rest_position,
        rotation: tap_state.target_rotation(),
        scale: Vec3::ONE,
    };

    let mut initial_node = accesskit::Node::new(accesskit::Role::Button);
    initial_node.set_label(card.oracle_name.clone());

    commands
        .spawn((
            card,
            slot,
            tap_state,
            CardHoverState::default(),
            CardFocusState::default(),
            physics,
            transform,
            RigidBody::Kinematic,
            Collider::cuboid(CARD_WIDTH, CARD_THICKNESS, CARD_HEIGHT),
            AccessibilityNode(initial_node),
        ))
        .id()
}

pub(crate) fn finite_or_zero(v: Vec3) -> Vec3 {
    if v.is_finite() { v } else { Vec3::ZERO }
}

pub(crate) fn normalize_or_identity(rotation: Quat) -> Quat {
    let len_sq = rotation.length_squared();
    if rotation.is_finite() && len_sq.is_finite() && len_sq > f32::EPSILON {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}
