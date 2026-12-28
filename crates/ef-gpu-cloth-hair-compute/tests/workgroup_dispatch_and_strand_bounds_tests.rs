use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, ComputeBoundsError, MAX_COMPUTE_BUFFER_BYTES,
    MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP, MAX_WEBGPU_WORKGROUPS_PER_DIM,
    canonical_scene_dispatch_budget, checked_buffer_bytes_pure, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, clamp_strand_segments_pure,
    clamp_workgroup_dispatch_pure,
};

#[test]
fn workgroup_dispatch_clamping_and_webgpu_limits() {
    assert_eq!(clamp_workgroup_dispatch_pure(0, 64), 0);
    assert_eq!(clamp_workgroup_dispatch_pure(1, 64), 1);
    assert_eq!(clamp_workgroup_dispatch_pure(65, 64), 2);
    assert_eq!(
        clamp_workgroup_dispatch_pure(u32::MAX, 1),
        MAX_WEBGPU_WORKGROUPS_PER_DIM
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(10, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(MAX_WEBGPU_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit {
            groups: MAX_WEBGPU_WORKGROUPS_PER_DIM + 1,
            max_groups: MAX_WEBGPU_WORKGROUPS_PER_DIM,
        })
    );

    let budget =
        canonical_scene_dispatch_budget(CLOTH_GRID_WIDTH, CLOTH_GRID_HEIGHT).expect("canonical");
    assert!(budget.cloth_workgroups >= 1);
    assert!(budget.hair_workgroups >= 1);
    assert!(budget.cloth_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert!(budget.hair_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
}

#[test]
fn strand_segment_caps_and_buffer_byte_overflow_guards() {
    assert_eq!(
        clamp_strand_segments_pure(u32::MAX, u32::MAX),
        (MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP)
    );
    assert_eq!(
        checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP + 1, 8),
        Err(ComputeBoundsError::StrandCountExceedsCap {
            strands: MAX_HAIR_STRANDS_CAP + 1,
            max_strands: MAX_HAIR_STRANDS_CAP,
        })
    );
    assert_eq!(
        checked_hair_buffer_bytes(32, MAX_SEGMENTS_PER_STRAND_CAP + 1),
        Err(ComputeBoundsError::SegmentsPerStrandExceedsCap {
            segments: MAX_SEGMENTS_PER_STRAND_CAP + 1,
            max_segments: MAX_SEGMENTS_PER_STRAND_CAP,
        })
    );
    assert_eq!(
        checked_buffer_bytes_pure(u64::MAX, 2, MAX_COMPUTE_BUFFER_BYTES),
        None
    );
    assert_eq!(
        checked_cloth_buffer_bytes(10_000, 10_000),
        Err(ComputeBoundsError::BufferSizeExceedsCap {
            bytes: 100_000_000 * 48,
            max_bytes: MAX_COMPUTE_BUFFER_BYTES,
        })
    );
}
