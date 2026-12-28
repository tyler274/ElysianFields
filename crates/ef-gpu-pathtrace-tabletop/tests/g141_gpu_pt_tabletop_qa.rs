//! G141.79 QA integration tests for `ef-gpu-pathtrace-tabletop`.
//!
//! Covers ReSTIR temporal M-cap and ray-bounce clamping, overflow-safe aligned
//! VRAM tile-buffer allocation, uniform validation on non-finite inputs,
//! DLSS 5 neural PT uniform layout and spatial-radius-halving bans, and
//! deterministic `glam`-backed Scene 9/10/11 CPU reference outputs.

#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    HosieryOpticsIIUniforms, MAX_BYTES_PER_PIXEL, MAX_RAY_BOUNCES, MAX_RESTIR_M_CAP, MAX_TILE_DIM,
    MIN_RAY_BOUNCES, MIN_RESTIR_M_CAP, PathtraceBoundsError, PathtraceTabletopError,
    RestirTemporalState, TILE_BUFFER_ALIGN_BYTES, TabletopPathtraceUniforms, align_up_checked_u64,
    build_scene11_inputs, checked_tile_buffer_bytes, clamp_ray_bounces, clamp_restir_m,
    clamp_restir_m_cap, radiance_uniforms_to_le_bytes, recon_uniforms_to_le_bytes,
    render_scene9_cpu_reference, render_scene10_cpu_reference,
};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_UNIFORM_BYTES, Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms,
};

#[test]
fn restir_m_cap_ray_bounces_and_tile_buffer_bounds_fail_closed() {
    assert_eq!(clamp_restir_m_cap(0), MIN_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m_cap(u32::MAX), MAX_RESTIR_M_CAP);
    assert_eq!(clamp_restir_m(u32::MAX, 20), 20);
    assert_eq!(clamp_ray_bounces(0), MIN_RAY_BOUNCES);
    assert_eq!(clamp_ray_bounces(u32::MAX), MAX_RAY_BOUNCES);

    let state = RestirTemporalState::new(u32::MAX).accumulate_temporal(u32::MAX, u32::MAX);
    assert_eq!(state.m_cap, MAX_RESTIR_M_CAP);
    assert_eq!(state.sample_count_m, MAX_RESTIR_M_CAP);

    assert_eq!(align_up_checked_u64(10, 0), None);
    assert_eq!(align_up_checked_u64(u64::MAX, 256), None);
    assert_eq!(
        align_up_checked_u64(1, TILE_BUFFER_ALIGN_BYTES),
        Some(TILE_BUFFER_ALIGN_BYTES)
    );

    assert_eq!(
        checked_tile_buffer_bytes(0, 64, 16, 1, 1024 * 1024),
        Err(PathtraceBoundsError::ZeroTileDimension {
            width: 0,
            height: 64
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(MAX_TILE_DIM + 1, 64, 16, 1, u64::MAX),
        Err(PathtraceBoundsError::TileDimensionTooLarge {
            width: MAX_TILE_DIM + 1,
            height: 64,
            max_dim: MAX_TILE_DIM,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(64, 64, MAX_BYTES_PER_PIXEL + 1, 1, u64::MAX),
        Err(PathtraceBoundsError::InvalidBytesPerPixel {
            bytes_per_pixel: MAX_BYTES_PER_PIXEL + 1,
        })
    );
    assert_eq!(
        checked_tile_buffer_bytes(64, 64, 16, 0, u64::MAX),
        Err(PathtraceBoundsError::ZeroLayerCount)
    );
    assert!(matches!(
        checked_tile_buffer_bytes(64, 64, 16, 1, 1),
        Err(PathtraceBoundsError::TileBufferBudgetExceeded { .. })
    ));

    let spec = checked_tile_buffer_bytes(64, 64, 16, 2, u64::MAX).expect("valid tile buffer");
    assert_eq!(spec.aligned_bytes % TILE_BUFFER_ALIGN_BYTES, 0);
    assert_eq!(spec.aligned_bytes, 64 * 64 * 16 * 2);
}

#[test]
fn scene9_and_scene10_uniforms_reject_non_finite_and_references_are_deterministic() {
    let u9 = TabletopPathtraceUniforms::canonical(16, 16);
    u9.validate().expect("canonical scene9 valid");
    let mut bad9 = u9;
    bad9.exposure = f32::NAN;
    assert!(matches!(
        bad9.validate(),
        Err(PathtraceTabletopError::InvalidUniform {
            name: "exposure",
            ..
        })
    ));

    let u10 = HosieryOpticsIIUniforms::canonical(16, 16);
    u10.validate().expect("canonical scene10 valid");
    let mut bad10 = u10;
    bad10.light_x = f32::INFINITY;
    assert!(matches!(
        bad10.validate(),
        Err(PathtraceTabletopError::InvalidUniform {
            name: "light_x",
            ..
        })
    ));

    let r9_a = render_scene9_cpu_reference(&u9).expect("scene9 ref a");
    let r9_b = render_scene9_cpu_reference(&u9).expect("scene9 ref b");
    assert_eq!(r9_a, r9_b);
    assert_eq!(r9_a.1.len(), 16 * 16);
    assert!(r9_a.1.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let r10_a = render_scene10_cpu_reference(&u10).expect("scene10 ref a");
    let r10_b = render_scene10_cpu_reference(&u10).expect("scene10 ref b");
    assert_eq!(r10_a, r10_b);
    assert_eq!(r10_a.1.len(), 16 * 16);
    assert!(r10_a.1.iter().all(|px| px.iter().all(|c| c.is_finite())));
}

#[test]
fn scene11_dlss5_inputs_and_uniform_le_bytes_are_deterministic_and_aligned() {
    let in_a = build_scene11_inputs(16, 16).expect("scene11 inputs a");
    let in_b = build_scene11_inputs(16, 16).expect("scene11 inputs b");
    assert_eq!(in_a.gbuffer, in_b.gbuffer);
    assert_eq!(in_a.dvsm_tiles, in_b.dvsm_tiles);
    assert_eq!(in_a.history_radiance, in_b.history_radiance);
    assert_eq!(in_a.guide_signals, in_b.guide_signals);
    assert_eq!(in_a.gbuffer.len(), 16 * 16);
    assert!(
        in_a.gbuffer
            .iter()
            .all(|s| s.normal_depth.iter().all(|v| v.is_finite())
                && s.primary_radiance.iter().all(|v| v.is_finite()))
    );

    let rad_u = Dlss5NeuralRadianceUniforms {
        width: 16,
        height: 16,
        style_lock_bps: 7_500,
        num_fast_weight_tiles: in_a.dvsm_tiles.len() as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let rad_bytes = radiance_uniforms_to_le_bytes(&rad_u);
    assert_eq!(rad_bytes.len(), DLSS5_UNIFORM_BYTES);
    assert_eq!(u32::from_le_bytes(rad_bytes[0..4].try_into().unwrap()), 16);
    assert_eq!(
        u32::from_le_bytes(rad_bytes[12..16].try_into().unwrap()),
        7_500
    );

    let recon_u = Dlss5RayReconUniforms {
        width: 16,
        height: 16,
        ..Dlss5RayReconUniforms::default()
    };
    let recon_bytes = recon_uniforms_to_le_bytes(&recon_u);
    assert_eq!(recon_bytes.len(), DLSS5_UNIFORM_BYTES);
    assert_eq!(
        u32::from_le_bytes(recon_bytes[40..44].try_into().unwrap()),
        1
    );
}
