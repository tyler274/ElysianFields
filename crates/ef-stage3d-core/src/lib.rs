//! Headless Stage3D v1.0 interchange schema, validator, and ARKit-to-VRM expression mapper.

#![forbid(unsafe_code)]

pub mod schema;
pub mod stage_timeline_and_stem_bounds;
pub mod validate;
pub mod vrm;

pub use schema::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace, SceneEntry,
    SoundCueType, SoundEvent, Stage3dAct, StageZone, VocalFx, VoiceBaseline,
};
pub use stage_timeline_and_stem_bounds::{
    DEFAULT_STEM_GAIN_BPS, MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, MIN_ACTIVE_STEM_CAP,
    MIN_STEM_GAIN_BPS, STAGE3D_BOUNDS_KANI_HARNESS_COUNT, StageCueWindow, StageTimelineBoundsError,
    StemPolyphonyState, clamp_active_stem_cap_pure, clamp_stem_gain_bps_pure,
    validate_cue_pair_monotonic_pure, validate_cue_timeline_slice, validate_cue_window_pure,
};
pub use validate::{
    STAGE3D_SCHEMA_VERSION, Stage3dValidationError, check_spoiler_firewall, validate_act,
};
pub use vrm::{VrmExpressionPose, map_beat_to_vrm_pose};
