//! Stage actor rig, deterministic zone blocking coordinates, and camera rig transforms.

use bevy::prelude::{Component, Resource, Vec3};
use ef_stage3d_core::{CameraShot, StageZone, VocalFx, VrmExpressionPose};
use serde::{Deserialize, Serialize};

/// Active vocal delivery state of a staged actor rig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpeakingState {
    #[default]
    Idle,
    Speaking,
}

/// ECS component tracking a performer's stage blocking, VRM pose, and vocal FX state.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct StageActorRig {
    pub actor_id: String,
    pub stage_zone: StageZone,
    pub world_position: Vec3,
    pub vrm_pose: VrmExpressionPose,
    pub active_vocal_fx: VocalFx,
    pub speaking_state: SpeakingState,
}

impl StageActorRig {
    /// Creates an idle actor rig positioned at the default coordinate for `stage_zone`.
    #[must_use]
    pub fn new(actor_id: impl Into<String>, stage_zone: StageZone) -> Self {
        Self {
            actor_id: actor_id.into(),
            stage_zone,
            world_position: stage_zone_position(stage_zone),
            vrm_pose: VrmExpressionPose::default(),
            active_vocal_fx: VocalFx::None,
            speaking_state: SpeakingState::Idle,
        }
    }
}

/// Maximum absolute stage camera target coordinate in meters.
pub const MAX_STAGE_TARGET_COORD_M: f32 = 10_000.0;

/// Maps each logical [`StageZone`] to a distinct deterministic 3D world position.
#[must_use]
pub const fn stage_zone_position(zone: StageZone) -> Vec3 {
    match zone {
        StageZone::OffstageNarrator => Vec3::new(0.0, 4.2, 6.5),
        StageZone::Center => Vec3::new(0.0, 0.0, 0.0),
        StageZone::StageLeft => Vec3::new(-3.5, 0.0, 0.5),
        StageZone::StageRight => Vec3::new(3.5, 0.0, 0.5),
        StageZone::Upstage => Vec3::new(0.0, 0.2, -3.2),
    }
}

/// Headless camera transform resource driven by Stage3D [`CameraShot`] presets.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct StageCameraRig {
    pub position: Vec3,
    pub look_at: Vec3,
    pub fov_deg: f32,
    pub active_shot: CameraShot,
}

impl Default for StageCameraRig {
    fn default() -> Self {
        let mut rig = Self {
            position: Vec3::ZERO,
            look_at: Vec3::ZERO,
            fov_deg: 58.0,
            active_shot: CameraShot::WideEstablish,
        };
        rig.apply_shot(CameraShot::WideEstablish, Vec3::ZERO);
        rig
    }
}

impl StageCameraRig {
    /// Applies a deterministic camera transform for `shot` framed relative to `target`.
    pub fn apply_shot(&mut self, shot: CameraShot, target: Vec3) {
        let (pos_offset, look_offset, fov_deg) = match shot {
            CameraShot::NarratorOverlook => {
                (Vec3::new(0.0, 3.6, 8.5), Vec3::new(0.0, 1.2, 0.0), 52.0)
            }
            CameraShot::WideEstablish => {
                (Vec3::new(0.0, 2.8, 10.5), Vec3::new(0.0, 1.0, 0.0), 58.0)
            }
            CameraShot::MediumTwoShot => {
                (Vec3::new(1.8, 1.7, 5.2), Vec3::new(0.0, 1.35, 0.0), 44.0)
            }
            CameraShot::CloseupDialogue => {
                (Vec3::new(0.35, 1.55, 2.1), Vec3::new(0.0, 1.48, 0.0), 32.0)
            }
            CameraShot::DramaticPush => {
                (Vec3::new(-0.9, 1.35, 3.1), Vec3::new(0.0, 1.42, 0.0), 28.0)
            }
        };

        let safe_target = Vec3::new(
            if target.x.is_finite() {
                target
                    .x
                    .clamp(-MAX_STAGE_TARGET_COORD_M, MAX_STAGE_TARGET_COORD_M)
            } else {
                0.0
            },
            if target.y.is_finite() {
                target
                    .y
                    .clamp(-MAX_STAGE_TARGET_COORD_M, MAX_STAGE_TARGET_COORD_M)
            } else {
                0.0
            },
            if target.z.is_finite() {
                target
                    .z
                    .clamp(-MAX_STAGE_TARGET_COORD_M, MAX_STAGE_TARGET_COORD_M)
            } else {
                0.0
            },
        );

        self.position = safe_target + pos_offset;
        self.look_at = safe_target + look_offset;
        self.fov_deg = fov_deg;
        self.active_shot = shot;
    }
}
