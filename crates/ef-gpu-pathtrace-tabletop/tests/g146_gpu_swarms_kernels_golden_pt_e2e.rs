#![forbid(unsafe_code)]
//! CPU-only end-to-end invariant tests for `ef-gpu-pathtrace-tabletop`:
//! ReSTIR M-cap and bounce-depth bounds, `u32::MAX`/`u64::MAX` tile-buffer overflow
//! rejection, Scene 9/10 uniform validation, and Scene 11 CPU fallback sanitization
//! on extreme `1e25`/`f32::MAX`/`NaN`/`Inf` inputs. Never initializes a live GPU adapter.

use ef_gpu_pathtrace_tabletop::{
    GpuInitMode, HosieryOpticsIIUniforms, MAX_BYTES_PER_PIXEL, MAX_PATHTRACE_DIMENSION,
    MAX_RAY_BOUNCES, MAX_RESTIR_M_CAP, MAX_VRAM_TILE_BUFFER_BYTES, MIN_RAY_BOUNCES,
    MIN_RESTIR_M_CAP, PathtraceBoundsError, RestirTemporalState, TILE_BUFFER_ALIGN_BYTES,
    TabletopPathtraceUniforms, align_up_checked_u64, build_scene11_inputs,
    checked_tile_buffer_bytes, clamp_ray_bounces, clamp_restir_m_cap, init_gpu_context,
    run_scene11_dlss5_neural_pt, run_scene11_pass1_cpu, run_scene11_pass2_cpu,
    validate_capture_dims,
};
use ef_shader_lab::dlss5_neural_pt::{Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms};

#[test]
fn restir_bounce_and_tile_buffer_bounds_reject_max_overflow() {
    assert_eq!(clamp_restir_m_cap(0), MIN_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m_cap(u32::MAX), MAX_RESTIR_M_CAP);
    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);
    let state = RestirTemporalState::new(u32::MAX).accumulate_temporal(u32::MAX, u32::MAX);
    assert_eq!(state.sample_count_m, MAX_RESTIR_M_CAP);

    assert_eq!(align_up_checked_u64(u64::MAX, 16), None);
    assert_eq!(align_up_checked_u64(64, 0), None);
    assert!(matches!(
        checked_tile_buffer_bytes(0, 16, 16, 1, MAX_VRAM_TILE_BUFFER_BYTES),
        Err(PathtraceBoundsError::ZeroTileDimension { .. })
    ));
    assert!(matches!(
        checked_tile_buffer_bytes(
            MAX_PATHTRACE_DIMENSION,
            MAX_PATHTRACE_DIMENSION,
            MAX_BYTES_PER_PIXEL,
            u32::MAX,
            u64::MAX
        ),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded { .. })
    ));
    assert!(validate_capture_dims(u32::MAX, 1).is_err());

    let valid = checked_tile_buffer_bytes(64, 64, 16, 2, MAX_VRAM_TILE_BUFFER_BYTES)
        .expect("valid tile buffer");
    assert_eq!(valid.aligned_bytes % TILE_BUFFER_ALIGN_BYTES, 0);
}

#[test]
fn scene9_scene10_uniforms_and_scene11_cpu_sanitize_extreme_inputs() {
    let mut u9 = TabletopPathtraceUniforms::canonical(64, 64);
    assert!(u9.validate().is_ok());
    u9.foil_intensity = f32::NAN;
    assert!(u9.validate().is_err());
    u9.foil_intensity = 1.0;
    u9.max_bounces = 0;
    assert!(u9.validate().is_err());

    let mut u10 = HosieryOpticsIIUniforms::canonical(64, 64);
    assert!(u10.validate().is_ok());
    u10.denier_min = 4.0;
    assert!(u10.validate().is_err());
    u10.denier_min = 10.0;
    u10.exposure = f32::INFINITY;
    assert!(u10.validate().is_err());

    let mut inputs = build_scene11_inputs(8, 8).expect("scene11 8x8");
    inputs.gbuffer[0].normal_depth = [1.0e25, f32::NAN, -1.0e25, f32::INFINITY];
    inputs.gbuffer[0].primary_radiance = [f32::MAX, -5.0, f32::NAN, 1.0];
    inputs.dvsm_tiles[0] = [f32::MAX, f32::NEG_INFINITY, f32::NAN, 1.0e25];
    inputs.guide_signals[0] = [1.0e25, f32::NAN, f32::MAX, -1.0];

    let u1 = Dlss5NeuralRadianceUniforms {
        width: 8,
        height: 8,
        num_fast_weight_tiles: inputs.dvsm_tiles.len() as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let u2 = Dlss5RayReconUniforms {
        width: 8,
        height: 8,
        forbid_spatial_radius_halving: 1,
        ..Dlss5RayReconUniforms::default()
    };
    let p1 = run_scene11_pass1_cpu(&u1, &inputs);
    let p2 = run_scene11_pass2_cpu(&u2, &p1, &inputs);
    assert_eq!(p1.len(), 64);
    assert_eq!(p2.len(), 64);
    assert!(p1.iter().all(|px| px.iter().all(|c| c.is_finite())));
    assert!(p2.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let ctx = init_gpu_context(GpuInitMode::ForceCpuFallback);
    let res = run_scene11_dlss5_neural_pt(&ctx, 32, 32, 5_000).expect("cpu fallback scene11");
    assert!(res.passed);
    assert!(res.adapter.skipped_no_adapter);
    assert_eq!(res.nan_inf_count_pass1, 0);
    assert_eq!(res.nan_inf_count_pass2, 0);
    assert_eq!(res.leaked_bytes, 0);
}
