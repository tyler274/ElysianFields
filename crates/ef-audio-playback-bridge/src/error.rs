//! Typed error definitions for `ef-audio-playback-bridge`.

use ef_audio_director::AudioDirectorError;
use ef_stage3d_theater_player::TheaterPlayerError;
use ef_voice_cast_bridge::VoiceBridgeError;
use thiserror::Error;

/// Unified error type returned by offline manifest loading, voice gating, mixing, and WAV encoding.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioPlaybackError {
    /// Failed to parse a YAML or JSON manifest document.
    #[error("manifest parse error in `{source_name}`: {reason}")]
    ManifestParse {
        /// Logical name or filename of the manifest input.
        source_name: String,
        /// Human-readable diagnostic describing the failure.
        reason: String,
    },

    /// Filesystem read failure when loading an offline manifest directory.
    #[error("io error reading `{path}`: {reason}")]
    Io {
        /// Path that failed to read.
        path: String,
        /// Error message returned by the operating system.
        reason: String,
    },

    /// Requested target does not support direct filesystem manifest loading (e.g. `wasm32`).
    #[error("unsupported operation on target `{target}`: {reason}")]
    UnsupportedTarget {
        /// Target architecture label.
        target: &'static str,
        /// Explanation of why the operation is unavailable.
        reason: String,
    },

    /// Requested boss transition ID was absent from the loaded manifest bundle.
    #[error("unknown boss transition `{boss_id}`")]
    UnknownBoss {
        /// Missing boss identifier.
        boss_id: String,
    },

    /// Requested soundscape cue ID was absent from the loaded manifest bundle.
    #[error("unknown soundscape cue `{cue_id}`")]
    UnknownSoundscape {
        /// Missing soundscape cue identifier.
        cue_id: String,
    },

    /// Invalid mixer render parameters (sample rate, durations, crossfade, or empty cues).
    #[error("invalid mixer configuration: {reason}")]
    InvalidMixerConfig {
        /// Explanation of the invalid setting.
        reason: String,
    },

    /// Fail-closed commercial voice gate rejected one or more assets.
    #[error("commercial voice gate blocked {blocked_count} asset(s): {blocked_ids}")]
    CommercialGateBlocked {
        /// Number of blocked voice assets.
        blocked_count: usize,
        /// Comma-separated list of rejected asset identifiers.
        blocked_ids: String,
    },

    /// RIFF/WAV header or payload validation failed.
    #[error("invalid WAV artifact: {reason}")]
    InvalidWav {
        /// Description of the malformed WAV structure.
        reason: String,
    },

    /// Error propagated from `ef-audio-director`.
    #[error("audio director error: {0}")]
    Director(#[from] AudioDirectorError),

    /// Error propagated from `ef-voice-cast-bridge`.
    #[error("voice cast bridge error: {0}")]
    VoiceBridge(#[from] VoiceBridgeError),

    /// Error propagated from `ef-stage3d-theater-player`.
    #[error("theater player error: {0}")]
    Theater(#[from] TheaterPlayerError),
}
