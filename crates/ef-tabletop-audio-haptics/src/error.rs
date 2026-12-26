//! Typed errors for [`crate::TabletopAudioHapticsDirector`].

use thiserror::Error;

/// Errors returned by configuration validation, clock advancement, or state serialization.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AudioHapticsError {
    /// `max_simultaneous_voices` must be at least 1.
    #[error("max_simultaneous_voices must be at least 1")]
    ZeroMaxVoices,
    /// A basis-point parameter exceeded `10_000` (100.00%).
    #[error("basis-point parameter `{field}` exceeded 10000: {value}")]
    InvalidBasisPoints { field: &'static str, value: u16 },
    /// OST crossfade duration must be strictly positive.
    #[error("ost_crossfade_ms must be at least 1, got {duration_ms}")]
    InvalidCrossfadeDuration { duration_ms: u32 },
    /// Monotonic simulation clock moved backwards.
    #[error("timestamp regression: current={current_ms}ms, requested={requested_ms}ms")]
    TimeRegression { current_ms: u64, requested_ms: u64 },
    /// JSON serialization or deserialization failed.
    #[error("serialization error: {0}")]
    Serialization(String),
}
