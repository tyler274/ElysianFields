//! Pure-CPU/config integration QA for `ef-gpu-holo-summon-render`:
//! shader validation bounds, pass/layer budget caps, and deterministic CPU reference contracts.
//! Zero live GPU hardware is initialized inside this test suite.

#![forbid(unsafe_code)]

use ef_gpu_holo_summon_render::{
    DEFAULT_HOLO_FRAME_BUDGET_US, DEFAULT_HOLO_RENDER_SIZE, HOLO_SUMMON_SCENE11_WGSL,
    HOLO_SUMMON_UNIFORM_BYTES, HoloSummonUniforms, MAX_FOIL_BLOOM_LAYERS, MAX_HOLO_DIMENSION,
    MAX_HOLO_FRAME_BUDGET_US, MAX_HOLO_RENDER_DIM, MIN_FOIL_BLOOM_LAYERS, MIN_HOLO_FRAME_BUDGET_US,
    OPACITY_BPS_SCALE, SCENE11_ENTRY_POINT, SCENE11_SHADER_NAME, allocate_holo_pass_budget_pure,
    blend_opacity_bps_pure, clamp_foil_bloom_layers_pure, clamp_holo_frame_budget_us_pure,
    clamp_opacity_bps_pure, push_foil_bloom_layers_pure, render_scene11_cpu_reference,
    validate_capture_dims, validate_scene11_shader, workgroup_dispatch_2d,
};

#[test]
fn holo_shader_and_uniform_config_bounds_validate_without_gpu() {
    let report = validate_scene11_shader().expect("Scene 11 WGSL must validate");
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, SCENE11_SHADER_NAME);
    assert!(
        report
            .entry_points
            .contains(&SCENE11_ENTRY_POINT.to_owned())
    );
    assert_eq!(report.bindings.len(), 3);
    assert_eq!(
        report.bindings[0].struct_byte_size,
        Some(HOLO_SUMMON_UNIFORM_BYTES as u32)
    );
    assert!(!HOLO_SUMMON_SCENE11_WGSL.is_empty());

    // Capture dimension guards fail closed on zero and oversize inputs.
    assert!(validate_capture_dims(0, 64).is_err());
    assert!(validate_capture_dims(64, 0).is_err());
    assert!(validate_capture_dims(MAX_HOLO_DIMENSION + 1, 64).is_err());
    assert!(validate_capture_dims(DEFAULT_HOLO_RENDER_SIZE, DEFAULT_HOLO_RENDER_SIZE).is_ok());

    let (gx, gy, gz) = workgroup_dispatch_2d(65, 33);
    assert_eq!((gx, gy, gz), (9, 5, 1));

    // Uniform validation rejects invalid zero dimensions and non-positive intensity.
    let valid = HoloSummonUniforms::canonical(32, 32);
    assert!(valid.validate().is_ok());

    let mut bad_zero = valid;
    bad_zero.width = 0;
    assert!(bad_zero.validate().is_err());

    let mut bad_intensity = valid;
    bad_intensity.holo_intensity = f32::NAN;
    assert!(bad_intensity.validate().is_err());
}

#[test]
fn pass_budget_foil_layers_and_opacity_blending_conserve_bounds() {
    const {
        assert!(DEFAULT_HOLO_RENDER_SIZE <= MAX_HOLO_RENDER_DIM);
    }
    assert_eq!(clamp_holo_frame_budget_us_pure(0), MIN_HOLO_FRAME_BUDGET_US);
    assert_eq!(
        clamp_holo_frame_budget_us_pure(u32::MAX),
        MAX_HOLO_FRAME_BUDGET_US
    );

    let pass_a = allocate_holo_pass_budget_pure(2_000, DEFAULT_HOLO_FRAME_BUDGET_US, 1_500);
    assert_eq!(pass_a.granted_us + pass_a.deferred_us, 1_500);
    assert!(pass_a.allocated_after_us <= DEFAULT_HOLO_FRAME_BUDGET_US);

    let pass_b = allocate_holo_pass_budget_pure(
        pass_a.allocated_after_us,
        DEFAULT_HOLO_FRAME_BUDGET_US,
        1_200,
    );
    assert_eq!(pass_b.granted_us + pass_b.deferred_us, 1_200);
    assert_eq!(pass_b.allocated_after_us, DEFAULT_HOLO_FRAME_BUDGET_US);

    assert_eq!(clamp_foil_bloom_layers_pure(0), MIN_FOIL_BLOOM_LAYERS);
    assert_eq!(clamp_foil_bloom_layers_pure(10_000), MAX_FOIL_BLOOM_LAYERS);
    let layers = push_foil_bloom_layers_pure(2, MAX_FOIL_BLOOM_LAYERS, 100);
    assert_eq!(layers.granted + layers.rejected, 100);
    assert!(layers.active_after <= layers.cap);

    assert_eq!(clamp_opacity_bps_pure(50_000), OPACITY_BPS_SCALE);
    assert_eq!(blend_opacity_bps_pure(5_000, 5_000), 7_500);
    assert!(blend_opacity_bps_pure(u16::MAX, u16::MAX) <= OPACITY_BPS_SCALE);
}

#[test]
fn cpu_reference_render_is_deterministic_finite_and_bounded() {
    let uniforms = HoloSummonUniforms::canonical(32, 32);
    let (frame_a, hdr_a) = render_scene11_cpu_reference(&uniforms).expect("cpu ref pass A");
    let (frame_b, hdr_b) = render_scene11_cpu_reference(&uniforms).expect("cpu ref pass B");

    assert_eq!(frame_a.width, 32);
    assert_eq!(frame_a.height, 32);
    assert_eq!(frame_a.pixels, frame_b.pixels);
    assert_eq!(hdr_a.len(), 32 * 32);
    assert_eq!(hdr_a.len(), hdr_b.len());

    for (pa, pb) in hdr_a.iter().zip(hdr_b.iter()) {
        for ch in 0..4 {
            assert!(pa[ch].is_finite(), "non-finite HDR channel {ch}");
            assert_eq!(pa[ch].to_bits(), pb[ch].to_bits());
        }
    }
}
