//! Typed error definitions for the dynamic board clarity governor.

use ef_arena_telemetry_hud::{AccessibilityError, TelemetryHudError};
use ef_gpu_ecs_swarms::SwarmError;
use ef_tabletop_hud_ux::TabletopHudError;
use thiserror::Error;

/// Errors emitted while validating or computing board readability governance.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BoardClarityError {
    /// Viewport dimensions must be strictly positive and finite.
    #[error("invalid viewport dimensions ({width_px}x{height_px}): {reason}")]
    InvalidViewport {
        /// Supplied viewport width in logical pixels.
        width_px: u32,
        /// Supplied viewport height in logical pixels.
        height_px: u32,
        /// Human-readable reason the viewport was rejected.
        reason: &'static str,
    },
    /// Arrow budget must be at least 1.
    #[error("invalid arrow budget {max_visible_arrows} (expected >= 1)")]
    InvalidArrowBudget {
        /// Supplied arrow visibility cap.
        max_visible_arrows: usize,
    },
    /// Safe-zone occlusion ceiling must be finite and within `0.0..=1.0`.
    #[error("invalid safe-zone occlusion limit: {detail}")]
    InvalidOcclusionLimit {
        /// Human-readable validation detail.
        detail: &'static str,
    },
    /// Combo-storm duration cap exceeded the `600 ms` responsiveness ceiling.
    #[error(
        "invalid combo-storm duration cap {requested_ms} ms (expected 0..={max_allowed_ms} ms)"
    )]
    InvalidStormDurationCap {
        /// Requested duration cap in milliseconds.
        requested_ms: u32,
        /// Maximum permitted ceiling (`600 ms`).
        max_allowed_ms: u32,
    },
    /// Accessibility or WCAG contrast validation failed.
    #[error("accessibility halo validation failed: {0}")]
    Accessibility(#[from] AccessibilityError),
    /// Upstream `ef-tabletop-hud-ux` grouping or stack computation failed.
    #[error("tabletop HUD grouping failed: {0}")]
    TabletopHud(#[from] TabletopHudError),
    /// Upstream `ef-arena-telemetry-hud` evaluation failed.
    #[error("arena telemetry HUD evaluation failed: {0}")]
    TelemetryHud(#[from] TelemetryHudError),
    /// Upstream `ef-gpu-ecs-swarms` soak evaluation failed.
    #[error("GPU ECS swarm soak failed: {0}")]
    GpuSwarm(#[from] SwarmError),
    /// JSON serialization failed.
    #[error("JSON serialization failed: {0}")]
    Serialization(String),
}
