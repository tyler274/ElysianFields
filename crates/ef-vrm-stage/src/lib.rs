//! Headless Bevy 0.20.1 3D stage play theater, VRM pose driver, and loopback Voicebox bridge.

pub mod error;
pub mod plugin;
pub mod rig;
pub mod voicebox;

pub use error::StageTheaterError;
pub use plugin::{
    StagePlaybackMode, StageTheaterController, StageTheaterPlugin, build_headless_stage_app,
};
pub use rig::{SpeakingState, StageActorRig, StageCameraRig, stage_zone_position};
pub use voicebox::{VoiceboxCueRequest, VoiceboxEndpoint, build_voicebox_cue_request};
