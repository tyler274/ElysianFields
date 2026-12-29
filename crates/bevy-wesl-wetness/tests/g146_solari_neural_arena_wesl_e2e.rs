#![forbid(unsafe_code)]
//! End-to-end invariant tests for `bevy-wesl-wetness`:
//! Silver Palace skin/cleavage wetness clamping, negative roughness/IOR/wetness
//! rejection and clamping, extreme `1e25`/`f32::MAX` vector/color finiteness,
//! porous cloth darkening, puddle ripples, weather FX, and pure-integer bounds.

use bevy_wesl_wetness::{
    MAX_CONTACT_ANGLE_DDEG, MAX_FILM_THICKNESS_UM, MAX_ROUGHNESS_BPS, MAX_WETNESS_BPS,
    MIN_ROUGHNESS_BPS, PuddleOpticalConfig, WeatherFxOpticalConfig, WetnessFilmBounds,
    WetnessOpticalConfig, WetnessPreset, apply_ldr_hue_preserving_clamp, evaluate_clearcoat_energy,
    evaluate_concavity_pool, evaluate_face_wetness_mask, evaluate_neckline_drip_transfer,
    evaluate_porous_wet_fabric, evaluate_puddle_ripple, evaluate_rivulet_sample,
    evaluate_satin_boning_specular, evaluate_weather_fx_sample, ior_to_f0,
    modulate_roughness_bps_pure, project_gravity_tangent, validate_contact_angle_ddeg,
    validate_film_thickness_um,
};

#[test]
fn skin_and_cleavage_wetness_clamping_holds_on_extreme_inputs() {
    let cfg = WetnessPreset::AnimeFacePreservedWetSkin
        .character_config()
        .expect("character wetness preset");
    cfg.validate().expect("preset config valid");

    for (raw_w, face, sup) in [
        (-1.0, 0.5, 0.8),
        (2.5, -0.5, 1.5),
        (f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
        (1.0e25, 0.0, 1.0),
    ] {
        let masked = evaluate_face_wetness_mask(raw_w, face, sup);
        assert!(masked.is_finite() && (0.0..=1.0).contains(&masked));
    }

    for (clav, cleav) in [
        (-5.0, -5.0),
        (1.0e25, 1.0e25),
        (f32::NAN, f32::INFINITY),
        (0.8, 0.9),
    ] {
        let pool = evaluate_concavity_pool(clav, cleav, &cfg);
        assert!(pool.is_finite() && (0.0..=1.0).contains(&pool));
    }

    let drip = evaluate_neckline_drip_transfer(f32::NAN, 1.0e25, &cfg);
    assert!(drip.is_finite() && (0.0..=1.0).contains(&drip));

    // Huge finite normals and gravity vectors fall back safely without NaN/Inf.
    let g_tan = project_gravity_tangent([1.0e25, 0.0, 0.0], [0.0, -1.0e25, 0.0]);
    assert!(g_tan.iter().all(|v| v.is_finite()));
    let riv = evaluate_rivulet_sample(
        [1.0e25, -1.0e25],
        [1.0e25, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        f32::MAX,
        -2.0,
        &cfg,
    );
    assert!(riv.droplet.is_finite() && (0.0..=1.0).contains(&riv.droplet));
    assert!(riv.wake.is_finite() && (0.0..=1.0).contains(&riv.wake));
    assert!(riv.slope_u.is_finite() && riv.slope_v.is_finite());
}

#[test]
fn negative_roughness_ior_and_extreme_specular_clamp_cleanly() {
    assert!((ior_to_f0(1.333) - 0.02037).abs() < 1.0e-3);
    assert!(ior_to_f0(-2.0).is_finite() && ior_to_f0(-2.0) == 0.0);
    assert!(ior_to_f0(f32::NAN).is_finite());
    assert!(ior_to_f0(1.0e25).is_finite() && ior_to_f0(1.0e25) <= 1.0);

    let bad_cfg = WetnessOpticalConfig {
        global_wetness: -0.5,
        clearcoat_ior: -1.333,
        film_roughness: -0.1,
        boning_roughness: -0.2,
        ..WetnessOpticalConfig::default()
    };
    assert!(bad_cfg.validate().is_err());

    let cc = evaluate_clearcoat_energy(0.0, 1.0e25, 2.0, 2.0, &bad_cfg);
    assert!(cc.is_finite() && cc >= 0.0);
    let boning = evaluate_satin_boning_specular(1.0e25, 0.0, 1.0e25, -1.0, &bad_cfg);
    assert!(boning.is_finite() && boning >= 0.0);

    let porous = evaluate_porous_wet_fabric([f32::MAX, -1.0, f32::NAN], 2.0, 2.0, 0.0, &bad_cfg);
    assert!(porous.wet_albedo.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(porous.luminance_ratio.is_finite());
    assert!(porous.chroma_ratio.is_finite());
    assert!(porous.damp_sheen.is_finite() && porous.damp_sheen >= 0.0);
    assert!(porous.sheer_boost.is_finite() && (0.0..=1.0).contains(&porous.sheer_boost));
}

#[test]
fn puddles_weather_fx_ldr_clamp_and_integer_film_bounds_hold() {
    let puddle_cfg = PuddleOpticalConfig {
        wetness: -1.0,
        puddle_edge_softness: 0.0,
        ripple_freq: f32::MAX,
        ..PuddleOpticalConfig::default()
    };
    assert!(puddle_cfg.validate().is_err());
    let puddle = evaluate_puddle_ripple([1.0e25, -1.0e25], f32::NAN, f32::MAX, true, &puddle_cfg);
    assert!(puddle.puddle_mask.is_finite() && (0.0..=1.0).contains(&puddle.puddle_mask));
    assert!(puddle.ripple_normal.iter().all(|v| v.is_finite()));
    assert!(puddle.cobble_dark_scale.is_finite());

    let fx_cfg = WeatherFxOpticalConfig {
        emissive_intensity: f32::MAX,
        tint: [f32::MAX, f32::NAN, -1.0],
        streak_softness: 0.0,
        ..WeatherFxOpticalConfig::default()
    };
    for is_lightning in [false, true] {
        let rgba = evaluate_weather_fx_sample(
            [1.0e25, -1.0e25],
            f32::NAN,
            f32::MAX,
            is_lightning,
            &fx_cfg,
        );
        assert!(rgba.iter().all(|c| c.is_finite() && *c >= 0.0));
        assert!(rgba[3] <= 1.0);
    }

    let ldr = apply_ldr_hue_preserving_clamp([f32::MAX, f32::INFINITY, f32::NAN], 0.98, true);
    assert!(ldr.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));

    assert!(validate_film_thickness_um(MAX_FILM_THICKNESS_UM + 1).is_err());
    assert!(validate_contact_angle_ddeg(MAX_CONTACT_ANGLE_DDEG + 1).is_err());
    let clamped = WetnessFilmBounds::new_clamped(u16::MAX, u16::MAX, u16::MAX, 0, u16::MAX);
    assert!(clamped.is_valid());
    assert_eq!(clamped.film_thickness_um(), MAX_FILM_THICKNESS_UM);
    assert_eq!(clamped.contact_angle_ddeg(), MAX_CONTACT_ANGLE_DDEG);
    assert_eq!(clamped.wetness_bps(), MAX_WETNESS_BPS);
    assert_eq!(clamped.dry_roughness_bps(), MIN_ROUGHNESS_BPS);
    assert_eq!(
        modulate_roughness_bps_pure(MAX_ROUGHNESS_BPS, MIN_ROUGHNESS_BPS, MAX_WETNESS_BPS),
        MIN_ROUGHNESS_BPS
    );
}
