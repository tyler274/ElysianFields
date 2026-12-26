//! Typed errors for live RTX 4090 Scene 11 holographic summon compute rendering.

use ef_diff_render::DiffRenderError;
use ef_gpu_arena_verifier::ArenaError;
use ef_shader_lab::ShaderLabError;
use thiserror::Error;

/// Maximum permitted capture dimension per axis.
pub const MAX_HOLO_DIMENSION: u32 = 2048;

/// Errors emitted by shader validation, GPU setup, dispatch, readback, verification, or JSON export.
#[derive(Debug, Error)]
pub enum HoloSummonRenderError {
    /// Requested capture dimensions were zero, overflowed, or exceeded [`MAX_HOLO_DIMENSION`].
    #[error(
        "invalid capture dimensions {width}x{height}: each axis must be in 1..={MAX_HOLO_DIMENSION}"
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
    /// `ef-shader-lab` validation, reflection, or cross-compilation failed.
    #[error("shader validation error: {0}")]
    ShaderLab(#[from] ShaderLabError),
    /// Reflected uniform layout did not match the host Rust ABI contract.
    #[error("uniform ABI mismatch for '{struct_name}': expected {expected} bytes, got {actual}")]
    UniformAbiMismatch {
        /// WGSL struct name.
        struct_name: &'static str,
        /// Expected byte span.
        expected: u32,
        /// Reflected byte span.
        actual: u32,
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
