//! ECS components and entity spawn helpers for physical 3D tabletop cards.

use avian3d::prelude::{Collider, RigidBody};
use bevy::prelude::{Commands, Component, Entity, Quat, Transform, Vec3};
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_mtg_tutorial::HighlightTarget;
use serde::{Deserialize, Serialize};

use crate::constants::{CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH};

/// Visual and physical posture of a card slab on the 3D tabletop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPoseState {
    /// Fanned along a player's hand arc.
    InHandFan,
    /// Actively lifted and steered by pointer or touch drag.
    Dragging,
    /// Seated upright on the battlefield or resting surface.
    #[default]
    Untapped,
    /// Rotated `-90°` around the Y axis on the battlefield.
    Tapped,
    /// Displayed along the shared LIFO stack rail.
    OnStackRail,
    /// Elevated on the player's command zone pedestal.
    CommandPedestal,
}

/// Authoritative ECS presentation component bound to a physical card slab.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TabletopCard {
    /// Rules engine instance identifier for this card.
    pub object_id: ObjectId,
    /// Owning player seat.
    pub owner: PlayerId,
    /// Current logical game zone.
    pub zone: ZoneKind,
    /// Current physical pose classification.
    pub pose: CardPoseState,
    /// Target world translation the interpolation system converges toward.
    pub target_translation: Vec3,
    /// Target world orientation the interpolation system converges toward.
    pub target_rotation: Quat,
}

impl TabletopCard {
    /// Creates a new tabletop card component with normalized target orientation.
    #[must_use]
    pub fn new(
        object_id: ObjectId,
        owner: PlayerId,
        zone: ZoneKind,
        pose: CardPoseState,
        target_translation: Vec3,
        target_rotation: Quat,
    ) -> Self {
        let safe_translation = if target_translation.is_finite() {
            target_translation
        } else {
            Vec3::ZERO
        };
        let safe_rotation = normalize_or_identity(target_rotation);
        Self {
            object_id,
            owner,
            zone,
            pose,
            target_translation: safe_translation,
            target_rotation: safe_rotation,
        }
    }

    /// Updates the desired world transform if the supplied values are finite.
    pub fn set_target(&mut self, translation: Vec3, rotation: Quat) {
        if translation.is_finite() {
            self.target_translation = translation;
        }
        let len_sq = rotation.length_squared();
        if rotation.is_finite() && len_sq.is_finite() && len_sq > f32::EPSILON {
            self.target_rotation = rotation.normalize();
        }
    }
}

/// Smoothly oscillating emphasis pulse linked to a tutorial highlight target.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TutorialHighlightPulse {
    /// Tutorial target element being highlighted.
    pub highlight_target: HighlightTarget,
    /// Normalized emissive pulse intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// Current oscillation phase angle in radians wrapped to `[0, 2π)`.
    pub phase_rad: f32,
}

impl TutorialHighlightPulse {
    /// Creates a new tutorial highlight pulse starting at mid-intensity (`0.5`).
    #[must_use]
    pub const fn new(highlight_target: HighlightTarget) -> Self {
        Self {
            highlight_target,
            intensity: 0.5,
            phase_rad: 0.0,
        }
    }
}

/// Spawns a kinematic card slab entity with standard MTG cuboid collider dimensions.
pub fn spawn_card_slab(
    commands: &mut Commands,
    card: TabletopCard,
    transform: Transform,
) -> Entity {
    commands
        .spawn((
            card,
            transform,
            RigidBody::Kinematic,
            Collider::cuboid(CARD_WIDTH, CARD_THICKNESS, CARD_HEIGHT),
        ))
        .id()
}

/// Returns a unit quaternion, falling back to [`Quat::IDENTITY`] for non-finite or zero values.
#[must_use]
pub(crate) fn normalize_or_identity(rotation: Quat) -> Quat {
    let len_sq = rotation.length_squared();
    if rotation.is_finite() && len_sq.is_finite() && len_sq > f32::EPSILON {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}
