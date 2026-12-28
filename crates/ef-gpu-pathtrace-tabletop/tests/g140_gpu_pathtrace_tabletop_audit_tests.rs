//! Regression tests for `ef-gpu-pathtrace-tabletop` audit hardening:
//! extreme finite light vectors (`f32::MAX`) without `NaN`/`Inf` propagation,
//! Scene 11 empty/short input guards, and non-finite motion-vector overflow safety.
#![forbid(unsafe_code)]

use ef_gpu_pathtrace_tabletop::{
    HosieryOpticsIIUniforms, TabletopPathtraceUniforms, build_scene11_inputs,
    render_scene9_cpu_reference, render_scene10_cpu_reference, run_scene11_pass1_cpu,
    run_scene11_pass2_cpu,
};
use ef_shader_lab::dlss5_neural_pt::{Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms};

#[test]
fn scene9_and_scene10_handle_extreme_finite_light_vectors_without_nan() {
    let mut u9 = TabletopPathtraceUniforms::canonical(8, 8);
    u9.area_light_x = f32::MAX;
    u9.area_light_y = f32::MAX;
    u9.area_light_z = 0.0;
    let (frame9, hdr9) = render_scene9_cpu_reference(&u9).expect("scene9 extreme light");
    assert_eq!(frame9.pixels.len(), 64);
    assert!(hdr9.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let mut u10 = HosieryOpticsIIUniforms::canonical(8, 8);
    u10.light_x = f32::MAX;
    u10.light_y = f32::MAX;
    u10.light_z = 0.0;
    let (frame10, hdr10) = render_scene10_cpu_reference(&u10).expect("scene10 extreme light");
    assert_eq!(frame10.pixels.len(), 64);
    assert!(hdr10.iter().all(|px| px.iter().all(|c| c.is_finite())));
}

#[test]
fn scene11_pass1_guards_empty_tiles_zero_dims_and_extreme_normals() {
    let mut inputs = build_scene11_inputs(4, 4).expect("scene11 inputs");
    let u_zero = Dlss5NeuralRadianceUniforms {
        width: 0,
        height: 4,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    assert!(run_scene11_pass1_cpu(&u_zero, &inputs).is_empty());

    // Extreme normal components and short tile count must stay finite and in bounds.
    inputs.gbuffer[0].normal_depth = [f32::MAX, f32::INFINITY, 0.0, 1.0];
    let u_short = Dlss5NeuralRadianceUniforms {
        width: 4,
        height: 4,
        num_fast_weight_tiles: 99,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let out = run_scene11_pass1_cpu(&u_short, &inputs);
    assert_eq!(out.len(), 16);
    assert!(out.iter().all(|px| px.iter().all(|c| c.is_finite())));

    inputs.dvsm_tiles.clear();
    assert!(run_scene11_pass1_cpu(&u_short, &inputs).is_empty());
}

#[test]
fn scene11_pass2_guards_infinite_motion_vectors_and_zero_dims() {
    let mut inputs = build_scene11_inputs(4, 4).expect("scene11 inputs");
    let u1 = Dlss5NeuralRadianceUniforms {
        width: 4,
        height: 4,
        num_fast_weight_tiles: inputs.dvsm_tiles.len() as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let p1 = run_scene11_pass1_cpu(&u1, &inputs);

    // -Infinity motion vector previously caused `px - i32::MIN` overflow panic.
    inputs.guide_signals[0] = [f32::NEG_INFINITY, f32::INFINITY, 0.5, 0.5];
    let u2 = Dlss5RayReconUniforms {
        width: 4,
        height: 4,
        forbid_spatial_radius_halving: 1,
        ..Dlss5RayReconUniforms::default()
    };
    let out = run_scene11_pass2_cpu(&u2, &p1, &inputs);
    assert_eq!(out.len(), 16);
    assert!(out.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let u2_zero = Dlss5RayReconUniforms {
        width: 0,
        height: 4,
        ..u2
    };
    assert!(run_scene11_pass2_cpu(&u2_zero, &p1, &inputs).is_empty());
}
