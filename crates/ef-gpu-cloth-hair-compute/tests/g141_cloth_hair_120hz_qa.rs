#![forbid(unsafe_code)]

//! G141 QA verifying 120 Hz XPBD cloth and LSS hair compute dispatch limits,
//! overflow-safe storage buffer sizing, shader ABI compliance, and zero-leak
//! deterministic CPU fallback runs.

use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, ComputeBoundsError, MAX_COMPUTE_BUFFER_BYTES,
    MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP, MAX_WEBGPU_WORKGROUPS_PER_DIM,
    canonical_scene_dispatch_budget, checked_buffer_bytes_pure, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, clamp_strand_segments_pure,
    clamp_workgroup_dispatch_pure, run_scene7_cpu_fallback, run_scene8_cpu_fallback,
    verify_cloth_shader_abi, verify_hair_shader_abi,
};

#[test]
fn canonical_cloth_and_hair_dispatch_budgets_fit_webgpu_limits() {
    let budget = canonical_scene_dispatch_budget(CLOTH_GRID_WIDTH, CLOTH_GRID_HEIGHT)
        .expect("canonical dispatch budget must fit");
    assert!(budget.cloth_workgroups > 0);
    assert!(budget.cloth_workgroups <= MAX_WEBGPU_WORKGROUPS_PER_DIM);
    assert!(budget.cloth_buffer_bytes > 0);
    assert!(budget.cloth_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert!(budget.hair_workgroups > 0);
    assert!(budget.hair_workgroups <= MAX_WEBGPU_WORKGROUPS_PER_DIM);
    assert!(budget.hair_buffer_bytes > 0);
    assert!(budget.hair_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
}

#[test]
fn dispatch_strand_and_buffer_sizing_guards_fail_closed_on_extremes() {
    assert_eq!(
        checked_workgroup_dispatch_pure(64, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    );
    assert_eq!(clamp_workgroup_dispatch_pure(0, 0), 0);
    assert_eq!(
        clamp_workgroup_dispatch_pure(u32::MAX, 1),
        MAX_WEBGPU_WORKGROUPS_PER_DIM
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(MAX_WEBGPU_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit {
            groups: MAX_WEBGPU_WORKGROUPS_PER_DIM + 1,
            max_groups: MAX_WEBGPU_WORKGROUPS_PER_DIM,
        })
    );

    assert_eq!(
        clamp_strand_segments_pure(u32::MAX, u32::MAX),
        (MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP)
    );
    assert_eq!(
        checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP + 1, 16),
        Err(ComputeBoundsError::StrandCountExceedsCap {
            strands: MAX_HAIR_STRANDS_CAP + 1,
            max_strands: MAX_HAIR_STRANDS_CAP,
        })
    );
    assert_eq!(
        checked_hair_buffer_bytes(64, MAX_SEGMENTS_PER_STRAND_CAP + 1),
        Err(ComputeBoundsError::SegmentsPerStrandExceedsCap {
            segments: MAX_SEGMENTS_PER_STRAND_CAP + 1,
            max_segments: MAX_SEGMENTS_PER_STRAND_CAP,
        })
    );

    assert!(checked_buffer_bytes_pure(u64::MAX, 64, MAX_COMPUTE_BUFFER_BYTES).is_none());
    assert!(matches!(
        checked_cloth_buffer_bytes(u32::MAX, u32::MAX),
        Err(ComputeBoundsError::BufferSizeOverflow
            | ComputeBoundsError::BufferSizeExceedsCap { .. })
    ));
}

#[test]
fn cloth_and_hair_shader_abis_and_cpu_fallbacks_are_deterministic_and_zero_leak() {
    verify_cloth_shader_abi().expect("cloth shader ABI valid");
    verify_hair_shader_abi().expect("hair shader ABI valid");

    let cloth_a = run_scene7_cpu_fallback(2).expect("scene 7 fallback a");
    let cloth_b = run_scene7_cpu_fallback(2).expect("scene 7 fallback b");
    assert_eq!(cloth_a.digest, cloth_b.digest);
    assert_eq!(cloth_a.leaked_bytes, 0);
    assert!(cloth_a.passed);

    let hair_a = run_scene8_cpu_fallback(2).expect("scene 8 fallback a");
    let hair_b = run_scene8_cpu_fallback(2).expect("scene 8 fallback b");
    assert_eq!(hair_a.digest, hair_b.digest);
    assert_eq!(hair_a.leaked_bytes, 0);
    assert!(hair_a.passed);
}
