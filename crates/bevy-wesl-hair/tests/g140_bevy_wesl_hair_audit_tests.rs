#![forbid(unsafe_code)]

use bevy_wesl_hair::{
    HairOpticalConfig, HairShadeFrame, apply_hair_tone_clamp, evaluate_angel_ring,
    evaluate_marschner_lobes, kajiya_kay_lobe, longitudinal_gaussian, shift_tangent,
};

#[test]
fn cpu_ref_hair_evaluators_stay_finite_on_non_finite_and_extreme_inputs() {
    let frame = HairShadeFrame {
        tangent: [f32::MAX, 0.0, 0.0],
        normal: [f32::NAN, 1.0, 0.0],
        light_dir: [f32::INFINITY, 0.5, 0.5],
        view_dir: [0.0, f32::NEG_INFINITY, 1.0],
    };
    let t = shift_tangent(frame.tangent, frame.normal, f32::NAN);
    assert!(t.iter().all(|c| c.is_finite()));

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(kajiya_kay_lobe([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], bad).is_finite());
        assert_eq!(longitudinal_gaussian(bad, 0.0, 0.2), 0.0);
        assert_eq!(longitudinal_gaussian(0.0, bad, 0.2), 0.0);
        assert_eq!(longitudinal_gaussian(0.0, 0.0, bad), 0.0);
    }

    let cfg = HairOpticalConfig {
        r_scale: f32::NAN,
        r_exponent: f32::INFINITY,
        r_shift: f32::NEG_INFINITY,
        tt_scale: f32::NAN,
        tt_exponent: f32::NAN,
        trt_scale: f32::INFINITY,
        trt_exponent: f32::NAN,
        trt_shift: f32::NAN,
        cuticle_tilt_rad: f32::NAN,
        angel_ring_intensity: f32::NAN,
        angel_ring_shift: f32::INFINITY,
        angel_ring_exponent: f32::NAN,
        angel_ring_wrap: f32::NAN,
        ..HairOpticalConfig::default()
    };

    let sample = evaluate_marschner_lobes(&frame, &cfg, f32::NAN);
    assert!(sample.lobe_r.is_finite() && sample.lobe_r >= 0.0);
    assert!(sample.lobe_tt.is_finite() && sample.lobe_tt >= 0.0);
    assert!(sample.lobe_trt.is_finite() && sample.lobe_trt >= 0.0);

    let ring = evaluate_angel_ring(&frame, f32::NAN, &cfg, f32::INFINITY, true);
    assert!(ring.is_finite() && ring >= 0.0);
}

#[test]
fn tone_clamp_sanitizes_non_finite_rgb_and_shoulder_without_nan() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let ldr = apply_hair_tone_clamp([bad, 2.0, 0.5], bad, true);
        assert!(
            ldr.iter()
                .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c))
        );
        let hdr = apply_hair_tone_clamp([bad, 2.0, -1.0], bad, false);
        assert!(hdr.iter().all(|&c| c.is_finite() && c >= 0.0));
    }
    let max_ldr = apply_hair_tone_clamp([f32::MAX, f32::MAX * 0.5, 0.0], 0.95, true);
    assert!(
        max_ldr
            .iter()
            .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c))
    );
}
