//! Live RTX 4090 / wgpu 30.0.2 XPBD cloth and LSS hair compute pipelines (Scenes 7 and 8) with arena leak verification.

#![forbid(unsafe_code)]

pub mod error;
mod gpu_ctx;
pub mod report;
pub mod scene7_cloth;
pub mod scene8_hair;
pub mod workgroup_dispatch_and_strand_bounds;

pub use error::GpuClothHairError;
pub use report::{
    GpuClothHairReport, ShaderCompileSummary, run_gpu_cloth_hair_showcase,
    run_gpu_cloth_hair_showcase_json, try_run_gpu_cloth_hair_showcase,
};
pub use scene7_cloth::{
    CLOTH_CAPSULE_BYTES, CLOTH_ENTRY_POINT, CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, CLOTH_SHADER_NAME,
    CLOTH_SOLVE_ITERS_PER_SUBSTEP, CLOTH_SUBSTEPS_PER_FRAME, CLOTH_UNIFORM_BYTES,
    CLOTH_VERTEX_BYTES, CLOTH_WORKGROUP_SIZE, ClothCapsuleGpu, ClothUniformsGpu, ClothVertexGpu,
    SCENE7_FRAME_COUNT, Scene7ClothResult, XPBD_CLOTH_SOLVE_WGSL, build_canonical_cloth_scene,
    execute_cloth_cpu_reference, run_scene7_cpu_fallback, verify_cloth_shader_abi,
};
pub use scene8_hair::{
    HAIR_ENTRY_POINT, HAIR_NODE_BYTES, HAIR_NODES_PER_STRAND, HAIR_SHADER_NAME, HAIR_STRAND_COUNT,
    HAIR_SUBSTEPS_PER_FRAME, HAIR_UNIFORM_BYTES, HAIR_WORKGROUP_SIZE, HairNodeGpu, HairUniformsGpu,
    LSS_HAIR_STRAND_STEP_WGSL, SCALP_CAPSULE_BYTES, SCENE8_FRAME_COUNT, ScalpCapsuleGpu,
    Scene8HairResult, build_canonical_hair_scene, execute_hair_cpu_reference,
    run_scene8_cpu_fallback, verify_hair_shader_abi,
};
pub use workgroup_dispatch_and_strand_bounds::{
    CLOTH_HAIR_BOUNDS_KANI_HARNESS_COUNT, CanonicalDispatchBudget, ComputeBoundsError,
    MAX_COMPUTE_BUFFER_BYTES, MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP,
    MAX_WEBGPU_WORKGROUPS_PER_DIM, MAX_WORKGROUP_SIZE, canonical_scene_dispatch_budget,
    checked_buffer_bytes_pure, checked_cloth_buffer_bytes, checked_hair_buffer_bytes,
    checked_workgroup_dispatch_pure, clamp_strand_segments_pure, clamp_workgroup_dispatch_pure,
};
