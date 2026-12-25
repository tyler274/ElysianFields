//! Typed error definitions for the headless 3D stage theater and Voicebox bridge.

use thiserror::Error;

/// Errors produced when loading acts, driving playback, or constructing Voicebox cues.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StageTheaterError {
    #[error("stage act validation failed: {0:?}")]
    ValidationFailed(Vec<String>),

    #[error("voicebox endpoint must be an HTTP loopback address, got `{0}`")]
    NonLoopbackVoiceboxEndpoint(String),

    #[error("commercial distribution blocks non-commercial voice for speaker `{speaker_id}`")]
    CommercialVoiceBlocked { speaker_id: String },

    #[error("unknown speaker `{0}`")]
    UnknownSpeaker(String),

    #[error("no active stage act loaded")]
    NoActiveAct,
}
