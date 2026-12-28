//! G148.48 E2E tests for `ef-gpu-pathtrace-tabletop`: capture dimension bounds,
//! tile buffer alignment/overflow guards, and ray bounce clamping invariants.

#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    MAX_PATHTRACE_DIMENSION, MAX_RAY_BOUNCES, MAX_VRAM_TILE_BUFFER_BYTES, MIN_RAY_BOUNCES,
    PathtraceBoundsError, TILE_BUFFER_ALIGN_BYTES, align_up_checked_u64, checked_tile_buffer_bytes,
    clamp_ray_bounces, validate_capture_dims,
};

#[test]
fn pathtrace_dims_alignment_tile_buffers_and_ray_bounces_fail_closed() {
    assert!(validate_capture_dims(0, 64).is_err());
    assert!(validate_capture_dims(64, 0).is_err());
    assert!(validate_capture_dims(MAX_PATHTRACE_DIMENSION + 1, 64).is_err());
    assert_eq!(validate_capture_dims(64, 32).expect("valid dims"), 2048);

    assert_eq!(align_up_checked_u64(1, 0), None);
    assert_eq!(align_up_checked_u64(u64::MAX, 256), None);
    let aligned = align_up_checked_u64(100, TILE_BUFFER_ALIGN_BYTES).expect("aligned");
    assert_eq!(aligned % TILE_BUFFER_ALIGN_BYTES, 0);
    assert!(aligned >= 100);

    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);

    assert!(matches!(
        checked_tile_buffer_bytes(0, 16, 16, 1, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroTileDimension { .. })
    ));
    let spec = checked_tile_buffer_bytes(64, 64, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES)
        .expect("valid tile spec");
    assert!(spec.aligned_bytes.is_multiple_of(TILE_BUFFER_ALIGN_BYTES));
    assert!(spec.aligned_bytes <= MAX_VRAM_TILE_BUFFER_BYTES);
    assert!(
        checked_tile_buffer_bytes(u32::MAX, u32::MAX, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES).is_err()
    );
}
