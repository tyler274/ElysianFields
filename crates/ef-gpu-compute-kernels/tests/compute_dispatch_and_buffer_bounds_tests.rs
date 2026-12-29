//! Integration tests for WebGPU workgroup dispatch ceilings, checked buffer byte
//! sizing, and tile partition coverage conservation.

use ef_gpu_compute_kernels::{
    ComputeDispatchBoundsError, MAX_BUFFER_BYTES, WEBGPU_MAX_WORKGROUPS_PER_DIM, WORKGROUP_SIZE_X,
    checked_buffer_bytes_pure, clamp_dispatch_dims_pure, dispatch_groups_checked_for,
    tile_partition_range_pure, validate_buffer_bytes_pure, validate_dispatch_dims_pure,
};

#[test]
fn dispatch_ceilings_and_buffer_sizing_fail_closed() {
    assert_eq!(
        clamp_dispatch_dims_pure(10, 70_000, 100_000),
        [
            10,
            WEBGPU_MAX_WORKGROUPS_PER_DIM,
            WEBGPU_MAX_WORKGROUPS_PER_DIM
        ]
    );
    assert_eq!(
        validate_dispatch_dims_pure(0, 1, 1),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    assert_eq!(
        validate_dispatch_dims_pure(1, WEBGPU_MAX_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'Y',
            value: WEBGPU_MAX_WORKGROUPS_PER_DIM + 1,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(validate_dispatch_dims_pure(64, 16, 1), Ok([64, 16, 1]));

    assert_eq!(
        dispatch_groups_checked_for(0),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    assert_eq!(dispatch_groups_checked_for(WORKGROUP_SIZE_X + 1), Ok(2));
    assert!(matches!(
        dispatch_groups_checked_for(u32::MAX),
        Err(ComputeDispatchBoundsError::DispatchDimTooLarge { .. })
    ));

    assert_eq!(
        validate_buffer_bytes_pure(10, 0),
        Err(ComputeDispatchBoundsError::ZeroStride)
    );
    assert_eq!(
        validate_buffer_bytes_pure(u64::MAX, 4),
        Err(ComputeDispatchBoundsError::BufferSizeOverflow)
    );
    assert_eq!(
        validate_buffer_bytes_pure(MAX_BUFFER_BYTES + 1, 1),
        Err(ComputeDispatchBoundsError::BufferTooLarge {
            bytes: MAX_BUFFER_BYTES + 1,
            max: MAX_BUFFER_BYTES,
        })
    );
    assert_eq!(
        checked_buffer_bytes_pure(1_024, 32, MAX_BUFFER_BYTES),
        Some(32_768)
    );
}

#[test]
fn tile_partition_covers_exact_total_elements_without_gaps_or_overlap() {
    let total = 250_u64;
    let tile_size = 64_u64;
    let mut covered = 0_u64;
    let mut expected_offset = 0_u64;

    for tile_idx in 0..4 {
        let (offset, len) = tile_partition_range_pure(total, tile_size, tile_idx);
        assert_eq!(offset, expected_offset);
        covered += len;
        expected_offset += len;
    }
    assert_eq!(covered, total);
    assert_eq!(tile_partition_range_pure(total, tile_size, 4), (total, 0));
    assert_eq!(
        tile_partition_range_pure(total, tile_size, u64::MAX),
        (total, 0)
    );
    assert_eq!(tile_partition_range_pure(total, 0, 0), (0, 0));
}
