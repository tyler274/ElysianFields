//! Typed errors for live RTX 4090 path-traced tabletop and hosiery optics II pipelines.

use ef_diff_render::DiffRenderError;
use ef_gpu_arena_verifier::ArenaError;
use thiserror::Error;

/// Maximum permitted square or rectangular capture dimension per axis.
pub const MAX_PATHTRACE_DIMENSION: u32 = 2048;

/// Errors emitted by GPU context setup, shader dispatch, readback, verification, or JSON export.
#[derive(Debug, Error)]
pub enum PathtraceTabletopError {
    /// Requested capture dimensions were zero, overflowed, or exceeded [`MAX_PATHTRACE_DIMENSION`].
    #[error(
        "invalid capture dimensions {width}x{height}: each axis must be in 1..={MAX_PATHTRACE_DIMENSION}"
    )]
    InvalidDimensions {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// Invalid uniform parameter (non-finite or out of physical range).
    #[error("invalid uniform parameter '{name}': {reason}")]
    InvalidUniform {
        /// Parameter name.
        name: &'static str,
        /// Validation failure explanation.
        reason: &'static str,
    },
    /// Staging or transient GPU arena verification failed.
    #[error("gpu arena error: {0}")]
    Arena(#[from] ArenaError),
    /// Differential rendering metric or frame validation failed.
    #[error("diff-render error: {0}")]
    DiffRender(#[from] DiffRenderError),
    /// GPU staging arena retained non-zero bytes after explicit free and `end_frame()`.
    #[error("gpu arena leak detected in {scene}: {leaked_bytes} bytes remained live")]
    ArenaLeak {
        /// Scene identifier.
        scene: &'static str,
        /// Remaining live bytes.
        leaked_bytes: u64,
    },
    /// Readback mapping failed.
    #[error("gpu buffer map failed: {0}")]
    BufferMap(String),
    /// Device polling or compute execution failed.
    #[error("gpu execution failed: {0}")]
    GpuExecution(String),
    /// Readback buffer length did not match the requested dispatch size.
    #[error("readback size mismatch: expected {expected} bytes, observed {actual} bytes")]
    ReadbackSizeMismatch {
        /// Expected byte length.
        expected: usize,
        /// Actual byte length.
        actual: usize,
    },
    /// JSON serialization failure.
    #[error("report serialization error: {0}")]
    Serialize(#[from] serde_json::Error),
}
