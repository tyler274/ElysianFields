//! Clean-room pure-Rust headphone-first binaural HRTF, early-reflection spatializer,
//! and unitary Hadamard FDN-8 dynamic room reverb DSP.
//!
//! Coordinates follow right-handed listener-local space: `+X` right, `+Y` up, `-Z` forward.

#![forbid(unsafe_code)]

pub mod biquad;
pub mod delay;
pub mod hrtf;
pub mod processor;
pub mod reverb;

pub use hrtf::{
    HrtfAngles, HrtfProcessor, ListeningMode, constant_power_gains, normalize_direction,
    pinna_notch_freq_hz, woodworth_itd_pair, woodworth_itd_seconds,
};
pub use processor::{BinauralSpatialProcessor, EarlyTapDsp, SpatialDspParams};
pub use reverb::{
    BASE_DELAYS_48K, FDN_CHANNELS, Fdn8Reverb, MAX_FEEDBACK_GAIN, hadamard8_orthonormal,
};

use thiserror::Error;

/// Standard speed of sound in dry air at 20 C (m/s).
pub const SPEED_OF_SOUND_M_S: f32 = 343.0;
/// Average human spherical head radius (m) for Woodworth ITD modeling.
pub const DEFAULT_HEAD_RADIUS_M: f32 = 0.0875;
/// Maximum number of directional early-reflection taps processed per source.
pub const MAX_EARLY_TAPS: usize = 16;
/// Minimum supported sample rate in Hz.
pub const MIN_SAMPLE_RATE_HZ: u32 = 8_000;
/// Maximum supported sample rate in Hz.
pub const MAX_SAMPLE_RATE_HZ: u32 = 192_000;

/// Typed errors returned during processor initialization.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum DspError {
    /// Requested sample rate is outside the supported `[8_000, 192_000]` Hz range.
    #[error("unsupported sample rate {0} Hz (expected 8000..=192000)")]
    UnsupportedSampleRate(u32),
}

/// Replaces non-finite (`NaN`/`Inf`) and subnormal-noise values with `0.0`.
#[inline]
#[must_use]
pub fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        if sample.abs() < 1.0e-24 { 0.0 } else { sample }
    } else {
        0.0
    }
}

/// Smooth soft-knee limiter guaranteeing output strictly inside `(-1.0, 1.0)`.
///
/// Linear below `0.85` for zero harmonic coloration at nominal levels, then
/// `tanh`-compressed smoothly above the knee.
#[inline]
#[must_use]
pub fn soft_limit(sample: f32) -> f32 {
    const KNEE: f32 = 0.85;
    const HEADROOM: f32 = 1.0 - KNEE;
    const CEIL: f32 = 0.9999;

    let s = sanitize_sample(sample);
    let abs = s.abs();
    if abs <= KNEE {
        s
    } else {
        let excess = (abs - KNEE) / HEADROOM;
        let compressed = (KNEE + HEADROOM * excess.tanh()).min(CEIL);
        compressed.copysign(s)
    }
}
