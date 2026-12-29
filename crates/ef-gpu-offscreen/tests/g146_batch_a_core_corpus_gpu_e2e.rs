//! G146.79 CPU-only E2E tests for `ef-gpu-offscreen`.
//!
//! Zero live GPU/RTX calls. Covers row-pitch overflow safety, clamped readback
//! layout bounds, and deterministic Scene 14 / Scene 16 CPU fallback reports.

#![forbid(unsafe_code)]

use ef_gpu_offscreen::{
    COPY_BYTES_PER_ROW_ALIGNMENT, DEFAULT_BYTES_PER_PIXEL, MAX_BYTES_PER_PIXEL, MAX_READBACK_BYTES,
    MAX_TARGET_DIM, SCENE16_DEFAULT_SIZE, TargetReadbackBoundError,
    align_row_pitch_256_checked_pure, compute_clamped_readback_layout_pure,
    compute_readback_layout_pure, execute_scene14_cpu_fallback, execute_scene16_cpu_fallback,
    validate_readback_layout_pure,
};

#[test]
fn offscreen_cpu_fallbacks_and_readback_bounds_hold() {
    assert_eq!(align_row_pitch_256_checked_pure(0), Some(0));
    assert_eq!(
        align_row_pitch_256_checked_pure(1),
        Some(COPY_BYTES_PER_ROW_ALIGNMENT)
    );
    assert_eq!(align_row_pitch_256_checked_pure(u64::MAX), None);

    let max_layout =
        compute_readback_layout_pure(MAX_TARGET_DIM, MAX_TARGET_DIM, MAX_BYTES_PER_PIXEL)
            .expect("max layout fits budget");
    assert_eq!(max_layout.total_readback_bytes, MAX_READBACK_BYTES);
    assert!(validate_readback_layout_pure(max_layout).is_ok());

    for (w, h, bpp) in [(0, 0, 0), (u32::MAX, u32::MAX, u32::MAX)] {
        let clamped = compute_clamped_readback_layout_pure(w, h, bpp).expect("clamped valid");
        assert!(validate_readback_layout_pure(clamped).is_ok());
        assert!(clamped.total_readback_bytes <= MAX_READBACK_BYTES);
    }
    assert_eq!(
        compute_readback_layout_pure(MAX_TARGET_DIM + 1, 1, DEFAULT_BYTES_PER_PIXEL),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: MAX_TARGET_DIM + 1,
            height: 1,
        })
    );

    let s14a = execute_scene14_cpu_fallback().expect("scene14 cpu a");
    let s14b = execute_scene14_cpu_fallback().expect("scene14 cpu b");
    assert_eq!(s14a.digest, s14b.digest);
    assert!(s14a.passed && s14a.strictly_monotonic);
    assert_eq!(s14a.leaked_bytes, 0);

    let s16a =
        execute_scene16_cpu_fallback(SCENE16_DEFAULT_SIZE, SCENE16_DEFAULT_SIZE).expect("s16 a");
    let s16b =
        execute_scene16_cpu_fallback(SCENE16_DEFAULT_SIZE, SCENE16_DEFAULT_SIZE).expect("s16 b");
    assert_eq!(s16a.digest, s16b.digest);
    assert!(s16a.passed);
    assert_eq!(
        (s16a.nan_count, s16a.inf_count, s16a.leaked_bytes),
        (0, 0, 0)
    );
}
