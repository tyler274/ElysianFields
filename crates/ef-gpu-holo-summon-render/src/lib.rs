//! Live RTX 4090 Scene 11 volumetric holographic summon and dual-layer hosiery/foil compute pipeline (`wgpu 30.0.2`).

#![forbid(unsafe_code)]

pub mod error;
pub mod gpu_ctx;
pub mod report;
pub mod scene11_holo_summon;

pub use error::{HoloSummonRenderError, MAX_HOLO_DIMENSION};
pub use gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, GpuInitMode, HoloRenderBackendKind,
    LiveGpuContext, init_gpu_context, validate_capture_dims, workgroup_dispatch_2d,
};
pub use report::{
    GpuHoloSummonRenderReport, run_gpu_holo_summon_showcase, run_gpu_holo_summon_showcase_json,
    run_gpu_holo_summon_showcase_with_mode,
};
pub use scene11_holo_summon::{
    FLAG_FOIL_CARD, FLAG_HOLO_SILHOUETTE, FLAG_HOSIERY_SPEC_ACTIVE, FLAG_HOSIERY_SPEC_MASKED,
    HOLO_SUMMON_SCENE11_WGSL, HOLO_SUMMON_UNIFORM_BYTES, HoloSummonUniforms, SCENE11_DEFAULT_SIZE,
    SCENE11_ENTRY_POINT, SCENE11_MIN_PSNR_DB, SCENE11_SHADER_NAME, SCENE11_UNIFORM_STRUCT_NAME,
    Scene11HoloSummonResult, render_scene11_cpu_reference, run_scene11_holo_summon,
    validate_scene11_shader,
};
