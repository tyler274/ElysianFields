//! Pure CPU and config contract QA tests for `ef-gpu-cloth-hair-compute`.
//!
//! Verifies WebGPU workgroup/dispatch sizing bounds, overflow-safe buffer sizing,
//! uniform ABI byte layouts, simulation sub-step stability, and deterministic
//! CPU fallback contracts without initializing live GPU hardware.

#![forbid(unsafe_code)]

use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, CLOTH_HAIR_BOUNDS_KANI_HARNESS_COUNT,
    CLOTH_SOLVE_ITERS_PER_SUBSTEP, CLOTH_SUBSTEPS_PER_FRAME, CLOTH_UNIFORM_BYTES,
    CLOTH_VERTEX_BYTES, CLOTH_WORKGROUP_SIZE, ClothUniformsGpu, ComputeBoundsError,
    GpuClothHairError, HAIR_NODE_BYTES, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT,
    HAIR_SUBSTEPS_PER_FRAME, HAIR_UNIFORM_BYTES, HAIR_WORKGROUP_SIZE, HairUniformsGpu,
    MAX_COMPUTE_BUFFER_BYTES, MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP,
    MAX_WEBGPU_WORKGROUPS_PER_DIM, MAX_WORKGROUP_SIZE, Scene7ClothResult, Scene8HairResult,
    canonical_scene_dispatch_budget, checked_buffer_bytes_pure, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, clamp_strand_segments_pure,
    clamp_workgroup_dispatch_pure, run_scene7_cpu_fallback, run_scene8_cpu_fallback,
    verify_cloth_shader_abi, verify_hair_shader_abi,
};

#[test]
fn workgroup_dispatch_budget_and_buffer_overflow_contracts() {
    assert_eq!(clamp_workgroup_dispatch_pure(0, 0), 0);
    assert_eq!(clamp_workgroup_dispatch_pure(1, 0), 1);
    assert_eq!(
        clamp_workgroup_dispatch_pure(MAX_WORKGROUP_SIZE, u32::MAX),
        1
    );
    assert_eq!(
        clamp_workgroup_dispatch_pure(MAX_WORKGROUP_SIZE + 1, u32::MAX),
        2
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(MAX_WEBGPU_WORKGROUPS_PER_DIM, 1),
        Ok(MAX_WEBGPU_WORKGROUPS_PER_DIM)
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(MAX_WEBGPU_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit {
            groups: MAX_WEBGPU_WORKGROUPS_PER_DIM + 1,
            max_groups: MAX_WEBGPU_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(0, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    );

    assert_eq!(
        clamp_strand_segments_pure(MAX_HAIR_STRANDS_CAP + 5, MAX_SEGMENTS_PER_STRAND_CAP + 5),
        (MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP)
    );
    let max_hair_bytes = (MAX_HAIR_STRANDS_CAP as u64)
        * (MAX_SEGMENTS_PER_STRAND_CAP as u64)
        * HAIR_NODE_BYTES as u64;
    assert!(max_hair_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert_eq!(
        checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP),
        Ok(max_hair_bytes)
    );
    assert_eq!(
        checked_buffer_bytes_pure(
            MAX_HAIR_STRANDS_CAP as u64,
            MAX_SEGMENTS_PER_STRAND_CAP as u64,
            u64::MAX
        ),
        Some((MAX_HAIR_STRANDS_CAP as u64) * (MAX_SEGMENTS_PER_STRAND_CAP as u64))
    );
    assert_eq!(
        checked_buffer_bytes_pure(u64::MAX, 2, MAX_COMPUTE_BUFFER_BYTES),
        None
    );

    let budget =
        canonical_scene_dispatch_budget(CLOTH_GRID_WIDTH, CLOTH_GRID_HEIGHT).expect("budget");
    let expected_cloth_verts = CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT;
    assert_eq!(
        budget.cloth_workgroups,
        expected_cloth_verts.div_ceil(CLOTH_WORKGROUP_SIZE)
    );
    assert_eq!(
        budget.cloth_buffer_bytes,
        (expected_cloth_verts as u64) * (CLOTH_VERTEX_BYTES as u64)
    );
    assert_eq!(
        budget.hair_workgroups,
        HAIR_STRAND_COUNT.div_ceil(HAIR_WORKGROUP_SIZE)
    );
    assert_eq!(
        budget.hair_buffer_bytes,
        (HAIR_STRAND_COUNT as u64) * (HAIR_NODES_PER_STRAND as u64) * (HAIR_NODE_BYTES as u64)
    );
    assert_eq!(
        checked_cloth_buffer_bytes(u32::MAX, u32::MAX),
        Err(ComputeBoundsError::BufferSizeOverflow)
    );
    assert!(matches!(
        checked_cloth_buffer_bytes(4_096, 4_096),
        Err(ComputeBoundsError::BufferSizeExceedsCap { .. })
    ));
    assert!(canonical_scene_dispatch_budget(u32::MAX, u32::MAX).is_err());
}

#[test]
fn uniform_abi_byte_layouts_and_shader_contracts() {
    assert_eq!(CLOTH_HAIR_BOUNDS_KANI_HARNESS_COUNT, 2);
    const {
        assert!(CLOTH_SUBSTEPS_PER_FRAME >= 1);
        assert!(CLOTH_SOLVE_ITERS_PER_SUBSTEP >= 1);
        assert!(HAIR_SUBSTEPS_PER_FRAME >= 1);
    }

    let cloth_u0 = ClothUniformsGpu::canonical(0);
    let cloth_u1 = ClothUniformsGpu::canonical(1);
    assert!(cloth_u0.dt_secs.is_finite() && cloth_u0.dt_secs > 0.0);
    let b0 = cloth_u0.to_le_bytes();
    let b1 = cloth_u1.to_le_bytes();
    assert_eq!(b0.len(), CLOTH_UNIFORM_BYTES);
    assert_eq!(
        u32::from_le_bytes([b0[8], b0[9], b0[10], b0[11]]),
        CLOTH_GRID_WIDTH
    );
    assert_eq!(
        u32::from_le_bytes([b0[12], b0[13], b0[14], b0[15]]),
        CLOTH_GRID_HEIGHT
    );
    assert_eq!(u32::from_le_bytes([b0[60], b0[61], b0[62], b0[63]]), 0);
    assert_eq!(u32::from_le_bytes([b1[60], b1[61], b1[62], b1[63]]), 1);

    let hair_u = HairUniformsGpu::canonical();
    assert!(hair_u.dt_secs.is_finite() && hair_u.dt_secs > 0.0);
    let hb = hair_u.to_le_bytes();
    assert_eq!(hb.len(), HAIR_UNIFORM_BYTES);
    assert_eq!(
        u32::from_le_bytes([hb[8], hb[9], hb[10], hb[11]]),
        HAIR_STRAND_COUNT
    );
    assert_eq!(
        u32::from_le_bytes([hb[12], hb[13], hb[14], hb[15]]),
        HAIR_NODES_PER_STRAND
    );

    verify_cloth_shader_abi().expect("cloth shader ABI matches host mirror");
    verify_hair_shader_abi().expect("hair shader ABI matches host mirror");
}

#[test]
fn cpu_fallback_rejects_zero_frames_and_is_deterministic_scene7() {
    assert!(matches!(
        run_scene7_cpu_fallback(0),
        Err(GpuClothHairError::InvalidConfig(_))
    ));

    let a = run_scene7_cpu_fallback(4).expect("scene7 fallback run A");
    let b = run_scene7_cpu_fallback(4).expect("scene7 fallback run B");
    assert!(a.passed && b.passed);
    assert_eq!(a.digest, b.digest);
    assert_eq!(a.max_constraint_error, b.max_constraint_error);
    assert_eq!(a.mean_constraint_error, b.mean_constraint_error);
    assert_eq!(a.pinned_vertex_drift, 0.0);
    assert_eq!(a.max_cpu_parity_err, 0.0);
    assert_eq!(a.non_finite_count, 0);
    assert_eq!(a.leaked_bytes, 0);
    assert!(a.min_capsule_clearance >= -1.0e-3);

    let json = serde_json::to_string(&a).expect("serialize scene7 result");
    let decoded: Scene7ClothResult = serde_json::from_str(&json).expect("deserialize scene7");
    assert_eq!(decoded.digest, a.digest);
    assert_eq!(decoded.vertex_count, CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT);
    assert_eq!(decoded.substeps_per_frame, CLOTH_SUBSTEPS_PER_FRAME);
    assert_eq!(
        decoded.solve_iterations_per_substep,
        CLOTH_SOLVE_ITERS_PER_SUBSTEP
    );
}

#[test]
fn cpu_fallback_rejects_zero_frames_and_is_deterministic_scene8() {
    assert!(matches!(
        run_scene8_cpu_fallback(0),
        Err(GpuClothHairError::InvalidConfig(_))
    ));

    let a = run_scene8_cpu_fallback(4).expect("scene8 fallback run A");
    let b = run_scene8_cpu_fallback(4).expect("scene8 fallback run B");
    assert!(a.passed && b.passed);
    assert_eq!(a.digest, b.digest);
    assert_eq!(a.max_segment_length_error, b.max_segment_length_error);
    assert_eq!(a.mean_segment_length_error, b.mean_segment_length_error);
    assert!(a.max_tangent_norm_err <= 1.0e-3);
    assert_eq!(a.pinned_root_drift, 0.0);
    assert_eq!(a.max_cpu_parity_err, 0.0);
    assert_eq!(a.non_finite_count, 0);
    assert_eq!(a.leaked_bytes, 0);
    assert!(a.min_scalp_clearance >= -1.0e-3);

    let json = serde_json::to_string(&a).expect("serialize scene8 result");
    let decoded: Scene8HairResult = serde_json::from_str(&json).expect("deserialize scene8");
    assert_eq!(decoded.digest, a.digest);
    assert_eq!(decoded.strand_count, HAIR_STRAND_COUNT);
    assert_eq!(decoded.nodes_per_strand, HAIR_NODES_PER_STRAND);
    assert_eq!(decoded.substeps_per_frame, HAIR_SUBSTEPS_PER_FRAME);
}
