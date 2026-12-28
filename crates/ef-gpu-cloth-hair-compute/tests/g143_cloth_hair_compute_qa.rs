//! G143 QA tests for `ef-gpu-cloth-hair-compute` dispatch/memory-budget
//! bounds, shader ABI checks, and deterministic CPU fallback execution.

#![forbid(unsafe_code)]

use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, ComputeBoundsError, MAX_COMPUTE_BUFFER_BYTES,
    MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP, MAX_WEBGPU_WORKGROUPS_PER_DIM,
    canonical_scene_dispatch_budget, checked_buffer_bytes_pure, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, clamp_strand_segments_pure,
    clamp_workgroup_dispatch_pure, run_scene7_cpu_fallback, run_scene8_cpu_fallback,
    verify_cloth_shader_abi, verify_hair_shader_abi,
};

#[test]
fn workgroup_dispatch_and_strand_buffer_caps_fail_closed() {
    assert_eq!(clamp_workgroup_dispatch_pure(0, 0), 0);
    assert_eq!(
        clamp_workgroup_dispatch_pure(u32::MAX, 1),
        MAX_WEBGPU_WORKGROUPS_PER_DIM
    );
    assert!(matches!(
        checked_workgroup_dispatch_pure(64, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    ));
    assert!(matches!(
        checked_workgroup_dispatch_pure(u32::MAX, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit { .. })
    ));

    assert_eq!(
        clamp_strand_segments_pure(u32::MAX, u32::MAX),
        (MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP)
    );
    assert_eq!(checked_buffer_bytes_pure(u64::MAX, 2, 1024), None);
    assert!(matches!(
        checked_cloth_buffer_bytes(u32::MAX, 2),
        Err(ComputeBoundsError::BufferSizeExceedsCap { .. })
    ));
    assert!(matches!(
        checked_cloth_buffer_bytes(u32::MAX, u32::MAX),
        Err(ComputeBoundsError::BufferSizeOverflow)
    ));
    assert!(matches!(
        checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP + 1, 8),
        Err(ComputeBoundsError::StrandCountExceedsCap { .. })
    ));
    assert!(matches!(
        checked_hair_buffer_bytes(16, MAX_SEGMENTS_PER_STRAND_CAP + 1),
        Err(ComputeBoundsError::SegmentsPerStrandExceedsCap { .. })
    ));

    let budget = canonical_scene_dispatch_budget(CLOTH_GRID_WIDTH, CLOTH_GRID_HEIGHT)
        .expect("canonical dispatch budget validates");
    assert!(budget.cloth_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert!(budget.hair_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert!(budget.cloth_workgroups > 0 && budget.hair_workgroups > 0);
}

#[test]
fn cloth_and_hair_shader_abi_verify_cleanly() {
    verify_cloth_shader_abi().expect("cloth ABI validates");
    verify_hair_shader_abi().expect("hair ABI validates");
}

#[test]
fn scene7_and_scene8_cpu_fallbacks_are_deterministic_and_zero_leak() {
    let c1 = run_scene7_cpu_fallback(2).expect("scene7 fallback");
    let c2 = run_scene7_cpu_fallback(2).expect("scene7 fallback");
    assert_eq!(c1.digest, c2.digest);
    assert_eq!(c1.non_finite_count, 0);
    assert_eq!(c1.leaked_bytes, 0);
    assert!(c1.passed);

    let h1 = run_scene8_cpu_fallback(2).expect("scene8 fallback");
    let h2 = run_scene8_cpu_fallback(2).expect("scene8 fallback");
    assert_eq!(h1.digest, h2.digest);
    assert_eq!(h1.non_finite_count, 0);
    assert_eq!(h1.leaked_bytes, 0);
    assert!(h1.passed);
}
