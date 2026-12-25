//! Typed error definitions for `ef-audio-director`.

use thiserror::Error;

/// Unified error type returned by audio director state-machine and mixer configuration helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioDirectorError {
    /// Unknown world/album key passed to [`crate::CombatMusicDirector`].
    #[error("unknown world album key '{key}' (expected one of: hss, jvi, xlu, pnc, amp)")]
    UnknownWorldAlbum {
        /// Raw world key supplied by the caller.
        key: String,
    },
    /// Invalid BPM value (`0` is rejected).
    #[error("invalid bpm {bpm}: must be > 0")]
    InvalidBpm {
        /// Invalid tempo in beats per minute.
        bpm: u16,
    },
    /// Invalid beats-per-bar meter (`0` is rejected).
    #[error("invalid beats_per_bar {beats_per_bar}: must be > 0")]
    InvalidMeter {
        /// Invalid beats per bar count.
        beats_per_bar: u8,
    },
    /// Invalid ducking rule configuration.
    #[error("invalid ducking rule: {reason}")]
    InvalidDuckingRule {
        /// Explanation of the invalid ducking configuration.
        reason: String,
    },
    /// Invalid gain value in decibels.
    #[error("invalid gain_db {gain_db}: must be finite")]
    InvalidGain {
        /// Stringified non-finite gain value.
        gain_db: String,
    },
}
