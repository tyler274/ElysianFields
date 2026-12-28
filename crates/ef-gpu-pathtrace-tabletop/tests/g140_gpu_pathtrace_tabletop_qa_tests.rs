//! Pure-CPU/config integration QA tests for tabletop path-tracing ReSTIR M-cap,
//! ray-bounce depth, VRAM tile-buffer bounds, and deterministic CPU fallback contracts.
//!
//! Never initializes live GPU hardware; exercises only `GpuInitMode::ForceCpuFallback`
//! and pure configuration/validation helpers.

#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    DEFAULT_RAY_BOUNCES, DEFAULT_RESTIR_M_CAP, GpuInitMode, MAX_BYTES_PER_PIXEL,
    MAX_PATHTRACE_DIMENSION, MAX_RAY_BOUNCES, MAX_RESTIR_M_CAP, MAX_TILE_DIM,
    MAX_VRAM_TILE_BUFFER_BYTES, MIN_BYTES_PER_PIXEL, MIN_RAY_BOUNCES, MIN_RESTIR_M_CAP,
    PathtraceBackendKind, PathtraceBoundsError, PathtraceTabletopError, RestirTemporalState,
    SCENE11_MIN_PSNR_DB, TILE_BUFFER_ALIGN_BYTES, align_up_checked_u64, build_scene11_inputs,
    checked_tile_buffer_bytes, clamp_ray_bounces, clamp_restir_m, clamp_restir_m_cap,
    init_gpu_context, run_gpu_pathtrace_tabletop_showcase_with_mode, run_scene11_dlss5_neural_pt,
    validate_capture_dims, workgroup_dispatch_2d,
};

#[test]
fn restir_m_cap_ray_bounce_and_vram_tile_buffer_bounds() {
    assert_eq!(clamp_restir_m_cap(0), MIN_RESTIR_M_CAP);
    assert_eq!(
        clamp_restir_m_cap(DEFAULT_RESTIR_M_CAP),
        DEFAULT_RESTIR_M_CAP
    );
    assert_eq!(clamp_restir_m_cap(u32::MAX), MAX_RESTIR_M_CAP);

    assert_eq!(clamp_restir_m(0, DEFAULT_RESTIR_M_CAP), MIN_RESTIR_M_CAP);
    assert_eq!(
        clamp_restir_m(u32::MAX, DEFAULT_RESTIR_M_CAP),
        DEFAULT_RESTIR_M_CAP
    );
    assert_eq!(clamp_restir_m(u32::MAX, u32::MAX), MAX_RESTIR_M_CAP);

    let acc = RestirTemporalState::new(DEFAULT_RESTIR_M_CAP).accumulate_temporal(15, 10);
    assert_eq!(acc.m_cap, DEFAULT_RESTIR_M_CAP);
    assert_eq!(acc.sample_count_m, DEFAULT_RESTIR_M_CAP);
    let sat = RestirTemporalState::new(u32::MAX).accumulate_temporal(u32::MAX, u32::MAX);
    assert_eq!(sat.m_cap, MAX_RESTIR_M_CAP);
    assert_eq!(sat.sample_count_m, MAX_RESTIR_M_CAP);

    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(DEFAULT_RAY_BOUNCES), DEFAULT_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);

    assert_eq!(align_up_checked_u64(0, TILE_BUFFER_ALIGN_BYTES), Some(0));
    assert_eq!(align_up_checked_u64(1, 16), Some(16));
    assert_eq!(align_up_checked_u64(16, 16), Some(16));
    assert_eq!(align_up_checked_u64(1, 0), None);
    assert_eq!(align_up_checked_u64(u64::MAX, 16), None);

    let spec = checked_tile_buffer_bytes(256, 256, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES)
        .expect("valid tile buffer");
    assert_eq!(spec.aligned_bytes % TILE_BUFFER_ALIGN_BYTES, 0);
    assert!(spec.aligned_bytes <= MAX_VRAM_TILE_BUFFER_BYTES);

    assert!(matches!(
        checked_tile_buffer_bytes(0, 256, 16, 1, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroTileDimension { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(MAX_TILE_DIM + 1, 16, 16, 1, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::TileDimensionTooLarge { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(
            64,
            64,
            MIN_BYTES_PER_PIXEL - 1,
            1,
            MAX_VRAM_TILE_BUFFER_BYTES
        ),
        Err(PathtraceBoundsError::InvalidBytesPerPixel { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(
            64,
            64,
            MAX_BYTES_PER_PIXEL + 1,
            1,
            MAX_VRAM_TILE_BUFFER_BYTES
        ),
        Err(PathtraceBoundsError::InvalidBytesPerPixel { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(64, 64, 16, 0, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroLayerCount)
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(256, 256, 16, 1, 1024),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded { .. })
    ));
}

#[test]
fn capture_dims_and_workgroup_dispatch_stay_bounded() {
    assert_eq!(validate_capture_dims(1, 1).expect("1x1 valid"), 1);
    assert_eq!(
        validate_capture_dims(256, 256).expect("256x256 valid"),
        65_536
    );
    assert_eq!(
        validate_capture_dims(MAX_PATHTRACE_DIMENSION, MAX_PATHTRACE_DIMENSION)
            .expect("max dims valid"),
        (MAX_PATHTRACE_DIMENSION as usize) * (MAX_PATHTRACE_DIMENSION as usize)
    );
    assert!(matches!(
        validate_capture_dims(0, 64),
        Err(PathtraceTabletopError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        validate_capture_dims(64, MAX_PATHTRACE_DIMENSION + 1),
        Err(PathtraceTabletopError::InvalidDimensions { .. })
    ));

    assert_eq!(workgroup_dispatch_2d(1, 1), (1, 1, 1));
    assert_eq!(workgroup_dispatch_2d(8, 8), (1, 1, 1));
    assert_eq!(workgroup_dispatch_2d(9, 17), (2, 3, 1));
}

#[test]
fn cpu_fallback_showcase_and_scene11_denoise_policies_are_deterministic_and_zero_leak() {
    let r1 = run_gpu_pathtrace_tabletop_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    let r2 = run_gpu_pathtrace_tabletop_showcase_with_mode(GpuInitMode::ForceCpuFallback, 32, 32);
    assert_eq!(r1.report_digest, r2.report_digest);
    assert_eq!(
        r1.adapter.backend_kind,
        PathtraceBackendKind::SkippedNoAdapterCpuFallback
    );
    assert!(r1.adapter.skipped_no_adapter);
    assert_eq!(r1.total_nan_pixels, 0);
    assert_eq!(r1.total_leaked_bytes, 0);
    assert!(r1.all_passed);
    assert!(r1.error_message.is_none());

    let inputs_a = build_scene11_inputs(16, 16).expect("scene11 inputs a");
    let inputs_b = build_scene11_inputs(16, 16).expect("scene11 inputs b");
    assert_eq!(inputs_a.gbuffer.len(), 256);
    assert_eq!(inputs_a.gbuffer, inputs_b.gbuffer);
    assert_eq!(inputs_a.dvsm_tiles, inputs_b.dvsm_tiles);
    let mut seen_classes = [false; 8];
    for sample in &inputs_a.gbuffer {
        assert!(sample.normal_depth.iter().all(|v| v.is_finite()));
        assert!(sample.primary_radiance.iter().all(|v| v.is_finite()));
        let cls = sample.roughness_class[1] as usize;
        assert!(cls < 8);
        seen_classes[cls] = true;
    }
    assert!(
        seen_classes.iter().all(|&s| s),
        "expected all 8 semantic classes"
    );

    let ctx = init_gpu_context(GpuInitMode::ForceCpuFallback);
    let s11 = run_scene11_dlss5_neural_pt(&ctx, 32, 32, 2_500).expect("scene11 cpu fallback");
    assert!(s11.passed);
    assert!(s11.adapter.skipped_no_adapter);
    assert!(s11.forbid_spatial_radius_halving);
    assert!(s11.style_lock_monotonic);
    assert_eq!(s11.nan_inf_count_pass1, 0);
    assert_eq!(s11.nan_inf_count_pass2, 0);
    assert_eq!(s11.leaked_bytes, 0);
    assert!(s11.psnr_pass1_db >= SCENE11_MIN_PSNR_DB);
    assert!(s11.psnr_pass2_db >= SCENE11_MIN_PSNR_DB);
}
