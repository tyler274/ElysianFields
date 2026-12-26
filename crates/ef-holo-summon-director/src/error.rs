//! Typed error definitions for holographic summon choreography, safe-zone clearance,
//! budget validation, and deterministic replay checks.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Convenience result alias for `ef-holo-summon-director`.
pub type Result<T> = std::result::Result<T, HoloSummonError>;

/// Errors emitted while compiling, validating, or stepping holographic summon sequences.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum HoloSummonError {
    /// A required identifier string was empty or whitespace-only.
    #[error("required identifier field '{field}' must not be empty")]
    EmptyIdentifier {
        /// Name of the offending identifier field.
        field: &'static str,
    },
    /// A camera rail spline had fewer than two control keyframes.
    #[error("camera rail requires at least 2 keyframes, found {count}")]
    InsufficientRailKeyframes {
        /// Number of control keyframes provided.
        count: usize,
    },
    /// Keyframe timestamps were not monotonically non-decreasing.
    #[error("keyframes out of chronological order at index {index}: {prev_ms} > {curr_ms}")]
    OutOfOrder {
        /// Offending keyframe index.
        index: usize,
        /// Previous keyframe timestamp in milliseconds.
        prev_ms: u64,
        /// Offending keyframe timestamp in milliseconds.
        curr_ms: u64,
    },
    /// A camera rail keyframe had a non-monotonic normalized time outside `0.0..=1.0`.
    #[error("camera rail keyframe {index} has invalid normalized time ordering")]
    InvalidRailTiming {
        /// Offending camera rail keyframe index.
        index: usize,
    },
    /// A keyframe timestamp exceeded `total_duration_ms`.
    #[error("keyframe {index} at {time_ms}ms exceeds total_duration_ms ({total_duration_ms}ms)")]
    TimestampPastEnd {
        /// Offending keyframe index.
        index: usize,
        /// Timestamp in milliseconds.
        time_ms: u64,
        /// Timeline total duration in milliseconds.
        total_duration_ms: u64,
    },
    /// `InstantTacticalSkip` timelines must never block turn progression.
    #[error("instant_tactical_skip timeline has non-zero blocking duration: {actual_ms}ms")]
    SkipModeBlocks {
        /// Observed non-zero blocking or total duration in milliseconds.
        actual_ms: u64,
    },
    /// A floating-point parameter contained `NaN` or infinity.
    #[error("non-finite float parameter '{field}' at index {index}")]
    NonFiniteParameter {
        /// Index of the offending keyframe or sample.
        index: usize,
        /// Field name carrying the invalid value.
        field: &'static str,
    },
    /// A camera rail control point or sampled pose violated an arena/UI safe-zone envelope.
    #[error("camera safe-zone clipping violation ({reason}) at '{label}'")]
    SafeZoneClipping {
        /// Label of the offending keyframe or sample point.
        label: String,
        /// Machine-readable reason describing the clipping violation.
        reason: String,
    },
    /// Particle burst count exceeded the active phase budget.
    #[error("particle budget exceeded in phase '{phase}': {actual} > {budget}")]
    ParticleBudgetExceeded {
        /// Phase name where the budget was exceeded.
        phase: String,
        /// Observed particle count.
        actual: u32,
        /// Configured budget ceiling.
        budget: u32,
    },
    /// Hitstop duration exceeded the active phase or total tier budget.
    #[error("hitstop budget exceeded in '{scope}': {actual_ms}ms > {budget_ms}ms")]
    HitstopBudgetExceeded {
        /// Phase label or `"total"` for sequence-wide hitstop cap.
        scope: String,
        /// Observed hitstop duration in milliseconds.
        actual_ms: u32,
        /// Configured hitstop ceiling in milliseconds.
        budget_ms: u32,
    },
    /// Boss Phase 2 transformation metadata was incomplete or inconsistent.
    #[error("invalid boss phase 2 transformation: {0}")]
    InvalidBossPhase2(String),
    /// A safe-zone envelope definition itself was invalid (e.g., inverted min/max bounds).
    #[error("invalid safe-zone bounds: {0}")]
    InvalidSafeZone(String),
    /// Stored FNV-1a digest disagreed with recomputed digest.
    #[error("digest mismatch for {scope}: expected {expected:#018x}, computed {computed:#018x}")]
    DigestMismatch {
        /// Which artifact failed digest verification.
        scope: &'static str,
        /// Stored digest value.
        expected: u64,
        /// Recomputed digest value.
        computed: u64,
    },
    /// JSON serialization or deserialization failed.
    #[error("serialization error: {0}")]
    Serialization(String),
}
