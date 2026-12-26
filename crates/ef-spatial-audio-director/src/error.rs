//! Typed error definitions for `ef-spatial-audio-director`.

use ef_audio_director::AudioDirectorError;
use ef_audio_playback_bridge::AudioPlaybackError;
use ef_voice_cast_bridge::VoiceBridgeError;
use thiserror::Error;

/// Unified error type returned by 3D spatial panning, attenuation, mixing, and gating.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SpatialAudioError {
    /// Invalid listener position or orientation basis vectors.
    #[error("invalid listener pose: {reason}")]
    InvalidListener {
        /// Explanation of the invalid listener state.
        reason: String,
    },

    /// Invalid 3D source coordinate (e.g. `NaN` or `Inf`).
    #[error("invalid source position for `{source_id}`: {reason}")]
    InvalidSourcePosition {
        /// Logical cue or actor identifier.
        source_id: String,
        /// Explanation of the invalid position.
        reason: String,
    },

    /// Invalid inverse-distance attenuation model configuration.
    #[error("invalid attenuation model: {reason}")]
    InvalidAttenuationConfig {
        /// Explanation of the invalid attenuation setting.
        reason: String,
    },

    /// Invalid sample rate or speaker layout configuration.
    #[error("invalid speaker layout configuration: {reason}")]
    InvalidSpeakerLayout {
        /// Explanation of the layout error.
        reason: String,
    },

    /// Invalid spatial mixer configuration (sample rate, durations, limiter, ducking).
    #[error("invalid spatial mixer configuration: {reason}")]
    InvalidMixerConfig {
        /// Explanation of the invalid mixer parameter.
        reason: String,
    },

    /// Fail-closed commercial voice gate rejected one or more cast entries.
    #[error("commercial voice gate blocked {blocked_count} asset(s): {blocked_ids}")]
    CommercialGateBlocked {
        /// Count of blocked assets.
        blocked_count: usize,
        /// Comma-separated list of blocked asset IDs.
        blocked_ids: String,
    },

    /// Error propagated from `ef-audio-director`.
    #[error("audio director error: {0}")]
    Director(#[from] AudioDirectorError),

    /// Error propagated from `ef-audio-playback-bridge`.
    #[error("audio playback bridge error: {0}")]
    Playback(#[from] AudioPlaybackError),

    /// Error propagated from `ef-voice-cast-bridge`.
    #[error("voice cast bridge error: {0}")]
    VoiceBridge(#[from] VoiceBridgeError),
}
