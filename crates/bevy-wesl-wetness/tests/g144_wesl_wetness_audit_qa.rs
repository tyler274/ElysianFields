//! G144.49 QA audit suite for `bevy-wesl-wetness`:
//! - Non-finite optical/UV/color/time inputs produce finite, clamped outputs
//! - Film thickness, contact angle, and roughness bounds fail closed
//! - Hue-preserving LDR clamp bounds peak channel `<= 1.0`

#![forbid(unsafe_code)]

use bevy_wesl_wetness::{
    MAX_CONTACT_ANGLE_DDEG, MAX_FILM_THICKNESS_UM, PuddleOpticalConfig, WeatherFxOpticalConfig,
    WetnessOpticalConfig, apply_ldr_hue_preserving_clamp, evaluate_clearcoat_energy,
    evaluate_porous_wet_fabric, evaluate_puddle_ripple, evaluate_rivulet_sample,
    evaluate_weather_fx_sample, ior_to_f0, validate_contact_angle_ddeg, validate_film_thickness_um,
};

#[test]
fn wetness_cpu_ref_sanitizes_non_finite_inputs() {
    let cfg = WetnessOpticalConfig::default();
    let f0 = ior_to_f0(f32::NAN);
    assert!(f0.is_finite() && (0.0..=1.0).contains(&f0));

    let riv = evaluate_rivulet_sample(
        [f32::NAN, f32::INFINITY],
        [0.0, 0.0, 0.0],
        [f32::NAN, 1.0, 0.0],
        f32::NEG_INFINITY,
        f32::NAN,
        &cfg,
    );
    assert!(riv.droplet.is_finite() && riv.wake.is_finite());
    assert!(riv.slope_u.is_finite() && riv.slope_v.is_finite());

    let fab = evaluate_porous_wet_fabric(
        [f32::NAN, f32::INFINITY, -1.0],
        f32::INFINITY,
        f32::NAN,
        f32::NAN,
        &cfg,
    );
    assert!(fab.wet_albedo.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(fab.luminance_ratio.is_finite() && fab.chroma_ratio.is_finite());

    let cc = evaluate_clearcoat_energy(f32::NAN, f32::INFINITY, f32::INFINITY, f32::NAN, &cfg);
    assert!(cc.is_finite() && cc >= 0.0);

    let puddle = evaluate_puddle_ripple(
        [f32::NAN, 0.5],
        f32::INFINITY,
        f32::NAN,
        true,
        &PuddleOpticalConfig::default(),
    );
    assert!(puddle.puddle_mask.is_finite());
    assert!(puddle.ripple_normal.iter().all(|v| v.is_finite()));

    let fx = evaluate_weather_fx_sample(
        [f32::NAN, f32::INFINITY],
        f32::NAN,
        f32::INFINITY,
        true,
        &WeatherFxOpticalConfig::default(),
    );
    assert!(fx.iter().all(|v| v.is_finite() && *v >= 0.0));
}

#[test]
fn wetness_bounds_and_ldr_clamp_hold() {
    assert!(validate_film_thickness_um(MAX_FILM_THICKNESS_UM).is_ok());
    assert!(validate_film_thickness_um(MAX_FILM_THICKNESS_UM + 1).is_err());
    assert!(validate_contact_angle_ddeg(MAX_CONTACT_ANGLE_DDEG).is_ok());
    assert!(validate_contact_angle_ddeg(MAX_CONTACT_ANGLE_DDEG + 1).is_err());

    let clamped = apply_ldr_hue_preserving_clamp([f32::INFINITY, 4.0, f32::NAN], 0.9, true);
    assert!(
        clamped
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );
}
