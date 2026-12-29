//! G141 integration QA tests for `ef-gpu-offscreen` covering readback layout
//! tamper checks, arena leak enforcement, WGSL shader/entry-point validation,
//! and deterministic zero-leak CPU fallbacks for Scenes 12, 13, and 15.

#![forbid(unsafe_code)]

use ef_gpu_arena_verifier::ArenaError;
use ef_gpu_offscreen::{
    COOP_VEC_HOSIERY_ENTRY_POINT, COOP_VEC_HOSIERY_MLP_WGSL, DEFAULT_BYTES_PER_PIXEL,
    GPU_ECS_PINGPONG_COMPACT_WGSL, GPU_ECS_SWARM_STEP_WGSL, HOSIERY_PSR_ENTRY_POINT,
    HOSIERY_TRANSMISSION_PSR_WGSL, MAX_BYTES_PER_PIXEL, MAX_OFFSCREEN_DIMENSION,
    SCENE12_LDR_MAX_CHANNEL_LIMIT, SCENE13_LDR_MAX_CHANNEL_LIMIT, SHADER_ENTRY_POINT,
    STAGING_ALIGNMENT_BYTES, SWARM_COMPACT_ENTRY_POINT, SWARM_STEP_ENTRY_POINT,
    TargetReadbackBoundError, UNIFORM_BUFFER_SIZE_BYTES, all_shader_sources,
    allocate_staging_arena, compute_readback_layout_pure, execute_scene12_cpu_fallback,
    execute_scene13_cpu_fallback, execute_scene15_cpu_fallback, validate_dimensions,
    validate_readback_layout_pure,
};

#[test]
fn readback_layout_tamper_and_staging_arena_leak_detection() {
    assert_eq!(
        compute_readback_layout_pure(16, 16, 0),
        Err(TargetReadbackBoundError::InvalidBytesPerPixel { bytes_per_pixel: 0 })
    );
    assert_eq!(
        compute_readback_layout_pure(16, 16, MAX_BYTES_PER_PIXEL + 1),
        Err(TargetReadbackBoundError::InvalidBytesPerPixel {
            bytes_per_pixel: MAX_BYTES_PER_PIXEL + 1
        })
    );

    let valid = compute_readback_layout_pure(37, 19, DEFAULT_BYTES_PER_PIXEL).expect("valid 37x19");
    assert!(validate_readback_layout_pure(valid).is_ok());

    let mut unaligned = valid;
    unaligned.padded_row_bytes += 1;
    assert!(matches!(
        validate_readback_layout_pure(unaligned),
        Err(TargetReadbackBoundError::UnalignedRowPitch { .. })
    ));

    let mut bad_unpadded = valid;
    bad_unpadded.unpadded_row_bytes += 4;
    assert_eq!(
        validate_readback_layout_pure(bad_unpadded),
        Err(TargetReadbackBoundError::ArithmeticOverflow)
    );

    let mut bad_total = valid;
    bad_total.total_readback_bytes += 256;
    assert_eq!(
        validate_readback_layout_pure(bad_total),
        Err(TargetReadbackBoundError::ArithmeticOverflow)
    );

    let mut arena = allocate_staging_arena(64 * 1024).expect("create arena");
    arena.begin_frame().expect("begin frame");
    let handle = arena
        .alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)
        .expect("alloc transient uniform");
    assert_eq!(handle.byte_offset % STAGING_ALIGNMENT_BYTES, 0);
    assert!(matches!(
        arena.end_frame(),
        Err(ArenaError::TransientLeakDetected {
            live_transient_count: 1,
            ..
        })
    ));
    arena.free(handle).expect("free transient uniform");
    arena.end_frame().expect("clean end frame");
    assert_eq!(arena.live_bytes(), 0);
}

#[test]
fn wgsl_shader_sources_entry_points_and_dimension_guards() {
    let canonical = all_shader_sources();
    assert_eq!(canonical.len(), 4);
    for (_, src) in canonical {
        assert!(src.is_ascii());
        assert!(src.contains(SHADER_ENTRY_POINT));
        assert!(src.contains("@workgroup_size(8, 8, 1)"));
        assert!(src.contains("@group(0) @binding(0)"));
        assert!(src.contains("@group(0) @binding(1)"));
    }

    for (src, entry) in [
        (GPU_ECS_SWARM_STEP_WGSL, SWARM_STEP_ENTRY_POINT),
        (GPU_ECS_PINGPONG_COMPACT_WGSL, SWARM_COMPACT_ENTRY_POINT),
        (COOP_VEC_HOSIERY_MLP_WGSL, COOP_VEC_HOSIERY_ENTRY_POINT),
        (HOSIERY_TRANSMISSION_PSR_WGSL, HOSIERY_PSR_ENTRY_POINT),
    ] {
        assert!(src.is_ascii());
        assert!(src.contains(entry));
    }

    assert!(validate_dimensions(0, 1).is_err());
    assert!(validate_dimensions(1, 0).is_err());
    assert!(validate_dimensions(MAX_OFFSCREEN_DIMENSION + 1, 16).is_err());
    assert!(validate_dimensions(16, MAX_OFFSCREEN_DIMENSION + 1).is_err());
}

#[test]
fn scene12_13_15_cpu_fallbacks_deterministic_finite_and_zero_leak() {
    let s12a = execute_scene12_cpu_fallback(32, 32).expect("scene12 cpu a");
    let s12b = execute_scene12_cpu_fallback(32, 32).expect("scene12 cpu b");
    assert_eq!(s12a.digest, s12b.digest);
    assert_eq!(s12a.leaked_bytes, 0);
    assert_eq!(s12a.nan_pixel_count, 0);
    assert_eq!(s12a.inf_pixel_count, 0);
    assert!(s12a.webgl2_ldr_max_channel <= SCENE12_LDR_MAX_CHANNEL_LIMIT);
    assert!(s12a.passed);

    let s13a = execute_scene13_cpu_fallback(64, 64).expect("scene13 cpu a");
    let s13b = execute_scene13_cpu_fallback(64, 64).expect("scene13 cpu b");
    assert_eq!(s13a.digest, s13b.digest);
    assert_eq!(s13a.leaked_bytes, 0);
    assert_eq!(s13a.nan_pixel_count, 0);
    assert_eq!(s13a.inf_pixel_count, 0);
    assert!(s13a.hybrid_ldr_max_channel <= SCENE13_LDR_MAX_CHANNEL_LIMIT);
    assert!(s13a.passed);

    let s15a = execute_scene15_cpu_fallback().expect("scene15 cpu a");
    let s15b = execute_scene15_cpu_fallback().expect("scene15 cpu b");
    assert_eq!(s15a.digest, s15b.digest);
    assert_eq!(s15a.leaked_bytes, 0);
    assert!(s15a.passed);
}
