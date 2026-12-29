//! Headless Bevy 0.20.1 3D stage play theater, VRM pose driver, and loopback Voicebox bridge.

#![forbid(unsafe_code)]

pub mod error;
pub mod plugin;
pub mod rig;
pub mod stage_camera_and_light_bounds;
pub mod voicebox;

pub use error::StageTheaterError;
#[cfg(feature = "vrm-animation")]
pub use plugin::{StageActorAnimationDriver, StageAnimationPlugin};
pub use plugin::{
    StageAnimationBeatEvent, StagePlaybackMode, StagePlaybackStats, StageTheaterController,
    StageTheaterPlugin, build_headless_stage_app,
};
pub use rig::{SpeakingState, StageActorRig, StageCameraRig, stage_zone_position};
pub use stage_camera_and_light_bounds::{
    DEFAULT_STAGE_CAMERA_DISTANCE_MM, DEFAULT_STAGE_CAMERA_FOV_DDEG, DEFAULT_STAGE_LIGHT_CAP,
    MAX_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_FOV_DDEG, MAX_STAGE_LIGHTS,
    MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, StageBoundsError, StageCameraParams,
    StageLightPoolState, VRM_STAGE_BOUNDS_KANI_HARNESS_COUNT, clamp_active_stage_lights_pure,
    clamp_stage_camera_distance_mm_pure, clamp_stage_camera_fov_ddeg_pure,
    clamp_stage_camera_params_pure, clamp_stage_light_cap_pure, validate_active_stage_lights_pure,
    validate_stage_camera_params_pure,
};
pub use voicebox::{VoiceboxCueRequest, VoiceboxEndpoint, build_voicebox_cue_request};
