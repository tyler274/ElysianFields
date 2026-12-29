#![forbid(unsafe_code)]

use bevy_wesl_wetness::{
    MAX_WETNESS_BPS, WetnessOpticalConfig, apply_ldr_hue_preserving_clamp,
    evaluate_neckline_drip_transfer, evaluate_porous_wet_fabric, evaluate_rivulet_sample,
    is_wetness_roughness_monotonic_pure,
};

#[test]
fn rain_wetness_rivulets_drying_and_ldr_clamp_stay_finite_and_bounded() {
    let cfg = WetnessOpticalConfig::default();
    let riv = evaluate_rivulet_sample(
        [f32::NAN, f32::INFINITY],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        f32::INFINITY,
        f32::INFINITY,
        &cfg,
    );
    assert!((0.0..=1.0).contains(&riv.droplet));
    assert!((0.0..=1.0).contains(&riv.wake));
    assert!((-1.0..=1.0).contains(&riv.slope_u));
    assert!((-1.0..=1.0).contains(&riv.slope_v));

    let drip = evaluate_neckline_drip_transfer(0.5, f32::INFINITY, &cfg);
    assert!(drip.is_finite() && (0.0..=1.0).contains(&drip));

    let porous = evaluate_porous_wet_fabric([-1.0, f32::NAN, f32::INFINITY], 1.0, 1.0, 0.3, &cfg);
    assert!(porous.wet_albedo.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(porous.sheer_boost.is_finite() && (0.0..=1.0).contains(&porous.sheer_boost));

    let ldr = apply_ldr_hue_preserving_clamp([f32::MAX, f32::INFINITY, f32::NAN], 0.95, true);
    assert!(ldr.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));

    assert!(is_wetness_roughness_monotonic_pure(
        6_800,
        680,
        0,
        MAX_WETNESS_BPS
    ));
}
