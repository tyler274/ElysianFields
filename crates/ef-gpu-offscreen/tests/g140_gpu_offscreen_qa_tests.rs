#![forbid(unsafe_code)]

use ef_gpu_offscreen::{
    CANONICAL_CAPTURE_SIZE, COPY_BYTES_PER_ROW_ALIGNMENT, DEFAULT_BYTES_PER_PIXEL,
    HOSIERY_OPTICAL_MIN_PSNR_DB, MAX_BYTES_PER_PIXEL, MAX_OFFSCREEN_DIMENSION, MAX_READBACK_BYTES,
    TargetReadbackBoundError, WebGpuContract, align_row_pitch_256_checked_pure,
    allocate_staging_arena, compute_clamped_readback_layout_pure, compute_readback_layout_pure,
    execute_scene14_cpu_fallback, execute_scene16_cpu_fallback, try_run_cpu_fallback_suite,
    validate_dimensions, validate_readback_layout_pure,
};

#[test]
fn offscreen_dimension_alignment_and_staging_arena_contracts() {
    assert!(validate_dimensions(0, 64).is_err());
    assert!(validate_dimensions(64, 0).is_err());
    assert!(validate_dimensions(MAX_OFFSCREEN_DIMENSION + 1, 64).is_err());
    assert!(validate_dimensions(64, MAX_OFFSCREEN_DIMENSION + 1).is_err());

    let canonical_bytes =
        validate_dimensions(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE).expect("512x512 rgba8");
    assert_eq!(canonical_bytes, 512 * 512 * 4);
    let arena = allocate_staging_arena(canonical_bytes).expect("staging arena");
    assert_eq!(arena.live_bytes(), 0);

    // WebGPU 256-byte row-pitch alignment and checked readback budget bounds.
    assert_eq!(align_row_pitch_256_checked_pure(0), Some(0));
    assert_eq!(align_row_pitch_256_checked_pure(1), Some(256));
    assert_eq!(
        align_row_pitch_256_checked_pure(u64::MAX - (COPY_BYTES_PER_ROW_ALIGNMENT - 2)),
        None
    );

    let layout = compute_readback_layout_pure(64, 64, DEFAULT_BYTES_PER_PIXEL).expect("64x64");
    assert!(
        layout
            .padded_row_bytes
            .is_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
    );
    assert!(layout.total_readback_bytes <= MAX_READBACK_BYTES);
    assert!(validate_readback_layout_pure(layout).is_ok());

    let clamped = compute_clamped_readback_layout_pure(u32::MAX, u32::MAX, u32::MAX)
        .expect("clamped max layout");
    assert_eq!(clamped.width, MAX_OFFSCREEN_DIMENSION);
    assert_eq!(clamped.height, MAX_OFFSCREEN_DIMENSION);
    assert_eq!(clamped.bytes_per_pixel, MAX_BYTES_PER_PIXEL);
    assert_eq!(clamped.total_readback_bytes, MAX_READBACK_BYTES);

    assert_eq!(
        compute_readback_layout_pure(MAX_OFFSCREEN_DIMENSION + 1, 8, DEFAULT_BYTES_PER_PIXEL),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: MAX_OFFSCREEN_DIMENSION + 1,
            height: 8,
        })
    );

    let contract = WebGpuContract::canonical();
    assert!(contract.staging_alignment_bytes > 0);
}

#[test]
fn cpu_fallback_optical_suite_meets_psnr_and_zero_leak_contracts() {
    let report = try_run_cpu_fallback_suite(64, 64).expect("cpu fallback 64x64");
    assert_eq!(report.width, 64);
    assert_eq!(report.height, 64);
    assert_eq!(report.results.len(), 4);
    assert_eq!(report.total_arena_live_bytes_after_free, 0);
    assert!(report.all_passed);

    for res in &report.results {
        assert!(res.golden_passed);
        assert_eq!(res.arena_live_bytes_after_free, 0);
        assert!(res.psnr_db.is_finite() && res.psnr_db >= res.threshold_psnr_db);
        assert!(res.ssim.is_finite() && res.ssim >= res.threshold_ssim);
    }

    assert!(HOSIERY_OPTICAL_MIN_PSNR_DB.is_finite() && HOSIERY_OPTICAL_MIN_PSNR_DB > 0.0);

    // Scene 16 CPU fallback parity & determinism check (no GPU required).
    let s16_a = execute_scene16_cpu_fallback(32, 32).expect("scene16 fallback a");
    let s16_b = execute_scene16_cpu_fallback(32, 32).expect("scene16 fallback b");
    assert_eq!(s16_a.digest, s16_b.digest);
    assert_eq!(s16_a.leaked_bytes, 0);
    assert_eq!(s16_a.nan_count, 0);
    assert_eq!(s16_a.inf_count, 0);
    assert!(s16_a.passed);
}

#[test]
fn scene14_vram_calibration_cpu_fallback_is_monotonic_and_zero_leak() {
    let report = execute_scene14_cpu_fallback().expect("scene14 cpu fallback");
    assert_eq!(report.presets.len(), 5);
    assert!(report.scale_divisor > 0);

    let mut prev_est = 0_u64;
    for preset in &report.presets {
        assert!(preset.estimated_total_mb >= prev_est);
        assert!(preset.calibration_ratio.is_finite() && preset.calibration_ratio >= 0.0);
        prev_est = preset.estimated_total_mb;
    }
    assert!(report.passed);
    assert_eq!(report.leaked_bytes, 0);
}
