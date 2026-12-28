//! G143 QA tests for `ef-gpu-pathtrace-tabletop` dispatch/VRAM tile-buffer
//! bounds, ReSTIR temporal M-cap clamping, and CPU fallback determinism.

#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    GpuInitMode, MAX_PATHTRACE_DIMENSION, MAX_RAY_BOUNCES, MAX_RESTIR_M_CAP,
    MAX_VRAM_TILE_BUFFER_BYTES, MIN_BYTES_PER_PIXEL, MIN_RAY_BOUNCES, MIN_RESTIR_M_CAP,
    PathtraceBoundsError, RestirTemporalState, TILE_BUFFER_ALIGN_BYTES, align_up_checked_u64,
    checked_tile_buffer_bytes, clamp_ray_bounces, clamp_restir_m, clamp_restir_m_cap,
    run_gpu_pathtrace_tabletop_showcase_with_mode, validate_capture_dims, workgroup_dispatch_2d,
};

#[test]
fn dispatch_capture_dims_and_restir_bounce_bounds() {
    assert!(validate_capture_dims(0, 64).is_err());
    assert!(validate_capture_dims(64, 0).is_err());
    assert!(validate_capture_dims(MAX_PATHTRACE_DIMENSION + 1, 64).is_err());
    assert_eq!(validate_capture_dims(64, 64).expect("valid dims"), 4096);

    assert_eq!(workgroup_dispatch_2d(0, 0), (0, 0, 1));
    assert_eq!(workgroup_dispatch_2d(1, 9), (1, 2, 1));
    assert_eq!(workgroup_dispatch_2d(64, 64), (8, 8, 1));

    assert_eq!(clamp_restir_m_cap(0), MIN_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m_cap(u32::MAX), MAX_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m(u32::MAX, 20), 20);
    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);

    let acc = RestirTemporalState::new(32).accumulate_temporal(u32::MAX, u32::MAX);
    assert_eq!(acc.m_cap, 32);
    assert_eq!(acc.sample_count_m, 32);
}

#[test]
fn vram_tile_buffer_alignment_overflow_and_budget_caps() {
    assert_eq!(align_up_checked_u64(0, 0), None);
    assert_eq!(align_up_checked_u64(u64::MAX, 16), None);
    assert_eq!(align_up_checked_u64(17, 16), Some(32));

    assert!(matches!(
        checked_tile_buffer_bytes(0, 16, 16, 1, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroTileDimension { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(
            16,
            16,
            MIN_BYTES_PER_PIXEL - 1,
            1,
            MAX_VRAM_TILE_BUFFER_BYTES
        ),
        Err(PathtraceBoundsError::InvalidBytesPerPixel { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(16, 16, 16, 0, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroLayerCount)
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(256, 256, 16, 1, 1024),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded { .. })
    ));

    let spec = checked_tile_buffer_bytes(64, 64, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES)
        .expect("valid tile buffer spec");
    assert_eq!(spec.aligned_bytes % TILE_BUFFER_ALIGN_BYTES, 0);
    assert!(spec.aligned_bytes <= MAX_VRAM_TILE_BUFFER_BYTES);
}

#[test]
fn cpu_fallback_showcase_is_deterministic_and_finite() {
    let a = run_gpu_pathtrace_tabletop_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    let b = run_gpu_pathtrace_tabletop_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    assert!(a.all_passed);
    assert_eq!(a.report_digest, b.report_digest);
    assert_eq!(a.total_nan_pixels, 0);
    assert_eq!(a.total_leaked_bytes, 0);
    assert!(a.adapter.skipped_no_adapter);
}
