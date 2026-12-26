//! Typed error variants for upscaler negotiation, Halton jitter generation,
//! reactive masks, ReSTIR policy checks, and frame-generation pacing.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Typed errors emitted by `ef-upscaler-framegen-bridge`.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum UpscalerError {
    /// Display or render resolution was zero or exceeded safe bounds.
    #[error("invalid resolution {width}x{height} (expected 1..=16384 per axis)")]
    InvalidResolution {
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
    },
    /// Caller supplied an invalid configuration parameter.
    #[error("invalid upscaler configuration: {0}")]
    InvalidConfig(String),
    /// A floating-point input was `NaN` or infinite.
    #[error("non-finite value supplied for {0}")]
    NonFiniteValue(String),
    /// Jitter phase sequence length was zero or above the supported cap.
    #[error("invalid Halton jitter phase count {count} (expected 1..=256)")]
    InvalidJitterPhaseCount {
        /// Requested phase count.
        count: u32,
    },
    /// Total VRAM requirement exceeded the platform budget even after fallback.
    #[error("VRAM budget exceeded: requested {requested_mb} MiB > limit {limit_mb} MiB")]
    VramBudgetExceeded {
        /// Total estimated VRAM footprint in MiB.
        requested_mb: u32,
        /// Configured hard VRAM budget in MiB.
        limit_mb: u32,
    },
    /// Frame-generation latency exceeded the Reflex-style ceiling.
    #[error(
        "frame-gen latency budget exceeded: estimated {estimated_ms_x100} / 100 ms > cap {cap_ms_x100} / 100 ms"
    )]
    LatencyBudgetExceeded {
        /// Estimated end-to-end latency in hundredths of a millisecond.
        estimated_ms_x100: u32,
        /// Maximum permitted latency in hundredths of a millisecond.
        cap_ms_x100: u32,
    },
    /// ReSTIR policy conflicted with the G32 Solari DLSS-RR default-off rule.
    #[error("ReSTIR policy conflict with {backend}: {reason}")]
    RestirPolicyConflict {
        /// Active upscaler backend label.
        backend: String,
        /// Diagnostic detail.
        reason: String,
    },
    /// Tactical UI bypass exclusion was violated while frame generation was active.
    #[error("UI bypass exclusion violated: {0}")]
    UiBypassViolation(String),
    /// Bridged `TTB-DVSM` contract reported a forbidden non-zero KV-cache footprint.
    #[error("zero KV-cache invariant violated: observed {observed_bytes} bytes")]
    ZeroKvCacheViolation {
        /// Observed non-zero KV-cache size.
        observed_bytes: usize,
    },
    /// JSON serialization failure while emitting a showcase report.
    #[error("report serialization failed: {0}")]
    Serialization(String),
}
