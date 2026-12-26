//! Typed error definitions for live GPU cloth and hair compute pipelines.

use ef_diff_render::DiffRenderError;
use ef_gpu_arena_verifier::ArenaError;
use ef_shader_lab::ShaderLabError;
use thiserror::Error;

/// Errors produced during shader validation, arena allocation, or live `wgpu` execution.
#[derive(Debug, Error)]
pub enum GpuClothHairError {
    /// WGSL validation, reflection, or cross-compilation failed.
    #[error("shader-lab validation error: {0}")]
    Shader(#[from] ShaderLabError),
    /// Fixed-budget GPU arena allocation or lifetime verification failed.
    #[error("gpu arena verifier error: {0}")]
    Arena(#[from] ArenaError),
    /// CPU physics setup or invariant check from `ef-cloth-hair-sim` failed.
    #[error("cloth/hair sim error: {0}")]
    Sim(#[from] ef_cloth_hair_sim::SimError),
    /// Differential rendering parity comparison failed.
    #[error("diff-render parity error: {0}")]
    DiffRender(#[from] DiffRenderError),
    /// GPU staging arena retained live bytes after teardown.
    #[error("gpu arena leak detected: {live_bytes} live bytes remained after free")]
    ArenaLeak {
        /// Number of unreleased bytes observed after `free()` and `end_frame()`.
        live_bytes: u64,
    },
    /// Invalid scene dimensions, frame count, or parameter configuration.
    #[error("invalid cloth/hair scene configuration: {0}")]
    InvalidConfig(&'static str),
    /// Async readback buffer mapping failed.
    #[error("staging buffer map failed: {0}")]
    BufferMap(String),
    /// Device polling or GPU execution failed.
    #[error("gpu execution failed: {0}")]
    GpuExecution(String),
    /// JSON serialization failed.
    #[error("report serialization failed: {0}")]
    Serialize(#[from] serde_json::Error),
}
