//! Live RTX 4090 Scene 11 volumetric holographic summon and dual-layer hosiery/foil compute pipeline (`wgpu 30.0.2`).

#![forbid(unsafe_code)]

pub mod error;
pub mod gpu_ctx;
pub mod holo_pass_budget_and_layer_bounds;
pub mod report;
pub mod scene11_holo_summon;

pub use error::{HoloSummonRenderError, MAX_HOLO_DIMENSION};
pub use gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, GpuInitMode, HoloRenderBackendKind,
    LiveGpuContext, init_gpu_context, validate_capture_dims, workgroup_dispatch_2d,
};
pub use holo_pass_budget_and_layer_bounds::{
    DEFAULT_FOIL_BLOOM_LAYERS, DEFAULT_HOLO_FRAME_BUDGET_US, DEFAULT_HOLO_RENDER_SIZE,
    LayerStackAllocation, MAX_FOIL_BLOOM_LAYERS, MAX_HOLO_FRAME_BUDGET_US, MAX_HOLO_RENDER_DIM,
    MIN_FOIL_BLOOM_LAYERS, MIN_HOLO_FRAME_BUDGET_US, OPACITY_BPS_SCALE, PassBudgetAllocation,
    allocate_holo_pass_budget_pure, blend_opacity_bps_pure, clamp_foil_bloom_layers_pure,
    clamp_holo_frame_budget_us_pure, clamp_opacity_bps_pure, push_foil_bloom_layers_pure,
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
