#![forbid(unsafe_code)]
//! Clean-room pure-Rust, `wasm32`-clean GPU compute shader crate containing four
//! `naga 30.0.2`-verified WESL `@compute @workgroup_size(64, 1, 1)` kernels,
//! byte-exact `#[repr(C)]` POD ABIs, deterministic CPU parity references, and
//! multi-backend reflection manifests.

pub mod abi;
pub mod compute_dispatch_and_buffer_bounds;
pub mod cpu_ref;
pub mod manifest;

pub use abi::{
    ACOUSTIC_FLAG_AIR_ABSORPTION, ACOUSTIC_FLAG_DOUBLE_SIDED, ACOUSTIC_PRIM_AABB,
    ACOUSTIC_PRIM_NONE, ACOUSTIC_PRIM_TRI, AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu,
    AcousticRayResultGpu, AcousticTriGpu, DEFAULT_ACOUSTIC_RAY_COUNT, DEFAULT_RAIN_PARTICLE_COUNT,
    DEFAULT_TOKEN_SWARM_COUNT, DEFAULT_WETNESS_ELEMENT_COUNT, INVALID_PRIM_INDEX, RainParticleGpu,
    RainSimUniforms, TOKEN_FLAG_BOX_CLIP, TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK,
    TokenCompactUniforms, TokenSwarmRecordGpu, WORKGROUP_SIZE_X, WetnessElementGpu,
    WetnessStepUniforms, ceil_div, dispatch_groups_for,
};
pub use compute_dispatch_and_buffer_bounds::{
    COMPUTE_DISPATCH_BOUNDS_KANI_HARNESS_COUNT, ComputeDispatchBoundsError, MAX_BUFFER_BYTES,
    WEBGPU_MAX_WORKGROUPS_PER_DIM, checked_buffer_bytes_pure, clamp_dispatch_dims_pure,
    clamp_workgroups_per_dim_pure, dispatch_groups_checked_for, tile_partition_range_pure,
    validate_buffer_bytes_pure, validate_dispatch_dims_pure,
};
pub use cpu_ref::{
    RainSimCounters, TokenCompactResult, WetnessCounters, compact_token_swarm_cpu,
    step_rain_splash_cpu, step_wetness_rivulet_cpu, trace_acoustic_ray_batch_cpu,
};
pub use manifest::{
    ComputeKernelError, ComputeKernelId, ComputeKernelSuiteReport, KernelManifestEntry,
    WESL_GPU_ACOUSTIC_RAY_BATCH, WESL_GPU_RAIN_SPLASH_SIM, WESL_GPU_TOKEN_SWARM_COMPACT,
    WESL_GPU_WETNESS_RIVULET_STEP, validate_all_kernels,
};
