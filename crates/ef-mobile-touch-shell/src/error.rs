//! Typed error definitions for the mobile touch shell crate.

use thiserror::Error;

/// Errors produced when validating configs, viewports, or serializing shell state.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum MobileShellError {
    #[error("invalid gesture configuration: {reason}")]
    InvalidGestureConfig { reason: String },

    #[error("invalid thermal pacer configuration: {reason}")]
    InvalidPacerConfig { reason: String },

    #[error(
        "invalid viewport dimensions: width={width_px}, height={height_px}, dpi_scale_bps={dpi_scale_bps}"
    )]
    InvalidViewport {
        width_px: u32,
        height_px: u32,
        dpi_scale_bps: u32,
    },

    #[error("invalid phase ring configuration: {reason}")]
    InvalidPhaseRingConfig { reason: String },

    #[error("unknown touch pointer id {pointer_id}")]
    UnknownPointer { pointer_id: u32 },

    #[error("invalid battery percentage {battery_pct}; expected 0..=100")]
    InvalidBatteryPercent { battery_pct: u8 },

    #[error("JSON serialization error: {0}")]
    Json(String),
}

impl From<serde_json::Error> for MobileShellError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err.to_string())
    }
}
