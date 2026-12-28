//! Live RTX 4090 path-traced tabletop and sheer/fishnet hosiery optics II compute pipelines (Scenes 9 and 10).

#![forbid(unsafe_code)]

pub mod error;
pub mod gpu_ctx;
pub mod report;
pub mod restir_reservoir_and_bounce_bounds;
pub mod scene10_hosiery_ii;
pub mod scene11_dlss5_neural_pt;
pub mod scene9_tabletop;

pub use error::{MAX_PATHTRACE_DIMENSION, PathtraceTabletopError};
pub use gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, GpuInitMode, LiveGpuContext,
    PathtraceBackendKind, init_gpu_context, validate_capture_dims, workgroup_dispatch_2d,
};
pub use report::{
    GpuPathtraceTabletopReport, run_gpu_pathtrace_tabletop_showcase,
    run_gpu_pathtrace_tabletop_showcase_json, run_gpu_pathtrace_tabletop_showcase_with_mode,
};
pub use restir_reservoir_and_bounce_bounds::{
    DEFAULT_RAY_BOUNCES, DEFAULT_RESTIR_M_CAP, MAX_BYTES_PER_PIXEL, MAX_RAY_BOUNCES,
    MAX_RESTIR_M_CAP, MAX_TILE_DIM, MAX_VRAM_TILE_BUFFER_BYTES, MIN_BYTES_PER_PIXEL,
    MIN_RAY_BOUNCES, MIN_RESTIR_M_CAP, PATHTRACE_BOUNDS_KANI_HARNESS_COUNT, PathtraceBoundsError,
    RestirTemporalState, TILE_BUFFER_ALIGN_BYTES, TileBufferSpec, align_up_checked_u64,
    checked_tile_buffer_bytes, clamp_ray_bounces, clamp_restir_m, clamp_restir_m_cap, clamp_u32,
};
pub use scene9_tabletop::{
    SCENE9_DEFAULT_SIZE, SCENE9_ENTRY_POINT, SCENE9_MIN_PSNR_DB, Scene9TabletopResult,
    TABLETOP_UNIFORM_BYTES, TabletopPathtraceUniforms, render_scene9_cpu_reference,
    run_scene9_tabletop,
};
pub use scene10_hosiery_ii::{
    HOSIERY_II_UNIFORM_BYTES, HosieryOpticsIIUniforms, SCENE10_DEFAULT_SIZE, SCENE10_ENTRY_POINT,
    SCENE10_MIN_PSNR_DB, Scene10HosieryIIResult, render_scene10_cpu_reference,
    run_scene10_hosiery_ii,
};
pub use scene11_dlss5_neural_pt::{
    DLSS5_GBUFFER_SAMPLE_BYTES, Dlss5GbufferSample, SCENE11_DEFAULT_SIZE, SCENE11_MIN_PSNR_DB,
    SCENE11_RADIANCE_ENTRY, SCENE11_RECON_ENTRY, Scene11Dlss5Result, Scene11Inputs,
    build_scene11_inputs, radiance_uniforms_to_le_bytes, recon_uniforms_to_le_bytes,
    run_scene11_dlss5_neural_pt, run_scene11_pass1_cpu, run_scene11_pass2_cpu,
};
