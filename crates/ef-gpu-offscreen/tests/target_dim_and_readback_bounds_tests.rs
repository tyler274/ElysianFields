#![forbid(unsafe_code)]

use ef_gpu_offscreen::target_dim_and_readback_bounds::{
    COPY_BYTES_PER_ROW_ALIGNMENT, DEFAULT_BYTES_PER_PIXEL, DEFAULT_TARGET_DIM, MAX_BYTES_PER_PIXEL,
    MAX_READBACK_BYTES, MAX_TARGET_DIM, MIN_BYTES_PER_PIXEL, MIN_TARGET_DIM,
    OFFSCREEN_BOUNDS_KANI_HARNESS_COUNT, TargetReadbackBoundError,
    align_row_pitch_256_checked_pure, clamp_bytes_per_pixel_pure, clamp_target_dim_pure,
    compute_clamped_readback_layout_pure, compute_readback_layout_pure,
    validate_bytes_per_pixel_pure, validate_readback_layout_pure, validate_target_dims_pure,
};
use ef_gpu_offscreen::{CANONICAL_CAPTURE_SIZE, MAX_OFFSCREEN_DIMENSION};

#[test]
fn target_dim_and_row_pitch_256_alignment_contract() {
    assert_eq!(DEFAULT_TARGET_DIM, CANONICAL_CAPTURE_SIZE);
    assert_eq!(MAX_TARGET_DIM, MAX_OFFSCREEN_DIMENSION);
    assert_eq!(OFFSCREEN_BOUNDS_KANI_HARNESS_COUNT, 2);

    assert_eq!(clamp_target_dim_pure(0), MIN_TARGET_DIM);
    assert_eq!(clamp_target_dim_pure(MAX_TARGET_DIM + 512), MAX_TARGET_DIM);
    assert_eq!(
        clamp_target_dim_pure(DEFAULT_TARGET_DIM),
        DEFAULT_TARGET_DIM
    );

    assert_eq!(
        validate_target_dims_pure(0, DEFAULT_TARGET_DIM),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: 0,
            height: DEFAULT_TARGET_DIM,
        })
    );
    assert_eq!(
        validate_target_dims_pure(DEFAULT_TARGET_DIM, MAX_TARGET_DIM + 1),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: DEFAULT_TARGET_DIM,
            height: MAX_TARGET_DIM + 1,
        })
    );

    assert_eq!(clamp_bytes_per_pixel_pure(0), MIN_BYTES_PER_PIXEL);
    assert_eq!(clamp_bytes_per_pixel_pure(64), MAX_BYTES_PER_PIXEL);
    assert_eq!(
        validate_bytes_per_pixel_pure(0),
        Err(TargetReadbackBoundError::InvalidBytesPerPixel { bytes_per_pixel: 0 })
    );
    assert_eq!(
        validate_bytes_per_pixel_pure(MAX_BYTES_PER_PIXEL + 1),
        Err(TargetReadbackBoundError::InvalidBytesPerPixel {
            bytes_per_pixel: MAX_BYTES_PER_PIXEL + 1,
        })
    );

    assert_eq!(align_row_pitch_256_checked_pure(0), Some(0));
    assert_eq!(align_row_pitch_256_checked_pure(1), Some(256));
    assert_eq!(align_row_pitch_256_checked_pure(256), Some(256));
    assert_eq!(align_row_pitch_256_checked_pure(257), Some(512));
    assert_eq!(
        align_row_pitch_256_checked_pure(u64::MAX - (COPY_BYTES_PER_ROW_ALIGNMENT - 1)),
        Some(u64::MAX - (COPY_BYTES_PER_ROW_ALIGNMENT - 1))
    );
    assert_eq!(
        align_row_pitch_256_checked_pure(u64::MAX - (COPY_BYTES_PER_ROW_ALIGNMENT - 2)),
        None
    );
}

#[test]
fn readback_layout_and_budget_bounds_contract() {
    let tiny = compute_readback_layout_pure(1, 1, DEFAULT_BYTES_PER_PIXEL).expect("1x1 rgba8");
    assert_eq!(tiny.unpadded_row_bytes, 4);
    assert_eq!(tiny.padded_row_bytes, 256);
    assert_eq!(tiny.total_readback_bytes, 256);
    assert!(validate_readback_layout_pure(tiny).is_ok());

    let canonical = compute_readback_layout_pure(
        DEFAULT_TARGET_DIM,
        DEFAULT_TARGET_DIM,
        DEFAULT_BYTES_PER_PIXEL,
    )
    .expect("512x512 rgba8");
    assert_eq!(canonical.unpadded_row_bytes, 2048);
    assert_eq!(canonical.padded_row_bytes, 2048);
    assert_eq!(canonical.total_readback_bytes, 512 * 2048);
    assert!(validate_readback_layout_pure(canonical).is_ok());

    let max_layout = compute_clamped_readback_layout_pure(u32::MAX, u32::MAX, u32::MAX)
        .expect("max clamped layout");
    assert_eq!(max_layout.width, MAX_TARGET_DIM);
    assert_eq!(max_layout.height, MAX_TARGET_DIM);
    assert_eq!(max_layout.bytes_per_pixel, MAX_BYTES_PER_PIXEL);
    assert_eq!(max_layout.total_readback_bytes, MAX_READBACK_BYTES);
    assert!(validate_readback_layout_pure(max_layout).is_ok());

    let mut unaligned = canonical;
    unaligned.padded_row_bytes = 2049;
    assert_eq!(
        validate_readback_layout_pure(unaligned),
        Err(TargetReadbackBoundError::UnalignedRowPitch {
            row_pitch_bytes: 2049,
        })
    );

    assert_eq!(
        compute_readback_layout_pure(MAX_TARGET_DIM + 1, 1, DEFAULT_BYTES_PER_PIXEL),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: MAX_TARGET_DIM + 1,
            height: 1,
        })
    );
}
