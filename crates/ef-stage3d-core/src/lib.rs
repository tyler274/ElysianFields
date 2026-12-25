//! Headless Stage3D v1.0 interchange schema, validator, and ARKit-to-VRM expression mapper.

pub mod schema;
pub mod validate;
pub mod vrm;

pub use schema::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace, SceneEntry,
    SoundCueType, SoundEvent, Stage3dAct, StageZone, VocalFx, VoiceBaseline,
};
pub use validate::{
    STAGE3D_SCHEMA_VERSION, Stage3dValidationError, check_spoiler_firewall, validate_act,
};
pub use vrm::{VrmExpressionPose, map_beat_to_vrm_pose};
