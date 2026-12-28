//! G144 audit QA tests for `ef-gpu-pathtrace-tabletop` covering Scene 11
//! non-finite radiance ceiling clamping and uniform validation.

#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    HosieryOpticsIIUniforms, TabletopPathtraceUniforms, build_scene11_inputs,
    run_scene11_pass1_cpu, run_scene11_pass2_cpu,
};
use ef_shader_lab::dlss5_neural_pt::{Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms};

#[test]
fn scene11_pass2_sanitizes_infinite_max_output_radiance_and_bad_inputs() {
    let width = 8;
    let height = 8;
    let mut inputs = build_scene11_inputs(width, height).expect("inputs build");
    inputs.dvsm_tiles[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
    inputs.gbuffer[0].normal_depth = [f32::NAN, f32::INFINITY, 0.0, 1.0];
    inputs.gbuffer[0].primary_radiance = [f32::INFINITY, f32::NAN, -5.0, 1.0];
    inputs.history_radiance[0] = [f32::INFINITY, f32::NAN, -1.0, 1.0];
    inputs.guide_signals[0] = [f32::NAN, f32::INFINITY, f32::NAN, f32::INFINITY];

    let u1 = Dlss5NeuralRadianceUniforms {
        width,
        height,
        max_radiance_clamp: f32::INFINITY,
        energy_conservation_cap: f32::INFINITY,
        multi_bounce_gain: f32::INFINITY,
        semantic_guide_weight: f32::NAN,
        dvsm_fast_weight_scale: f32::INFINITY,
        num_fast_weight_tiles: inputs.dvsm_tiles.len() as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let p1 = run_scene11_pass1_cpu(&u1, &inputs);
    assert_eq!(p1.len(), (width * height) as usize);
    for px in &p1 {
        assert!(
            px.iter().all(|c| c.is_finite() && *c >= 0.0 && *c <= 64.0),
            "pass1 leaked non-finite/unbounded pixel: {px:?}"
        );
    }

    let u2 = Dlss5RayReconUniforms {
        width,
        height,
        max_output_radiance: f32::INFINITY,
        micro_detail_strength: f32::NAN,
        temporal_alpha_min: f32::NAN,
        temporal_alpha_max: f32::INFINITY,
        reactive_weight: f32::NAN,
        transparency_preserve_weight: f32::INFINITY,
        forbid_spatial_radius_halving: 1,
        ..Dlss5RayReconUniforms::default()
    };
    let mut poisoned_p1 = p1;
    poisoned_p1[0] = [f32::INFINITY, f32::NAN, -1.0, 1.0];
    let p2 = run_scene11_pass2_cpu(&u2, &poisoned_p1, &inputs);
    assert_eq!(p2.len(), (width * height) as usize);
    for px in &p2 {
        assert!(
            px.iter().all(|c| c.is_finite() && *c >= 0.0 && *c <= 64.0),
            "pass2 leaked non-finite/unbounded pixel: {px:?}"
        );
    }
}

#[test]
fn scene9_and_scene10_uniforms_reject_non_finite_parameters() {
    let mut u9 = TabletopPathtraceUniforms::canonical(32, 32);
    assert!(u9.validate().is_ok());
    u9.coat_ior = f32::NAN;
    assert!(u9.validate().is_err());

    let mut u10 = HosieryOpticsIIUniforms::canonical(32, 32);
    assert!(u10.validate().is_ok());
    u10.exposure = f32::INFINITY;
    assert!(u10.validate().is_err());
    u10.exposure = 1.0;
    u10.denier_min = 40.0;
    u10.denier_max = 10.0;
    assert!(u10.validate().is_err());
}
