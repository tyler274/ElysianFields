//! G143 QA tests for `bevy-wesl-gemstone` dispersion bounds, bounce caps,
//! uniform ABI validation, and non-finite `cpu_ref` optical sanitization.

#![forbid(unsafe_code)]

use bevy_wesl_gemstone::cpu_ref::{
    cauchy_ior, clamp_ldr_hue_preserving, critical_angle_rad, effective_absorption_rgb,
    fresnel_exact_dielectric, fresnel_schlick_dielectric,
};
use bevy_wesl_gemstone::{
    DEFAULT_ABBE_NUMBER, DEFAULT_DIAMOND_IOR_MILLI, GEMSTONE_UNIFORM_BYTES, GemstoneBoundsError,
    GemstoneOpticalBounds, GemstoneParamError, GemstonePlaneUniforms, IntaglioShaderMode,
    MAX_ABBE_NUMBER, MAX_GEM_BOUNCES, MAX_GEMSTONE_BOUNCES, MAX_GEMSTONE_IOR_MILLI,
    MIN_ABBE_NUMBER, MIN_GEM_BOUNCES, MIN_GEMSTONE_IOR_MILLI, clamp_abbe_number_pure,
    clamp_gem_bounces_pure, clamp_gemstone_ior_milli_pure, clamp_gemstone_optical_bounds_pure,
    default_profile_bounces_pure, dispersion_spread_milli_pure, validate_abbe_number_pure,
    validate_gem_bounces_pure, validate_gemstone_ior_milli_pure,
    validate_gemstone_optical_bounds_pure,
};

#[test]
fn gemstone_optical_bounds_and_bounce_caps_validate_cleanly() {
    assert_eq!(
        std::mem::size_of::<GemstonePlaneUniforms>(),
        GEMSTONE_UNIFORM_BYTES
    );
    assert_eq!(MAX_GEM_BOUNCES, MAX_GEMSTONE_BOUNCES);

    assert_eq!(clamp_gemstone_ior_milli_pure(0), MIN_GEMSTONE_IOR_MILLI);
    assert_eq!(
        clamp_gemstone_ior_milli_pure(u32::MAX),
        MAX_GEMSTONE_IOR_MILLI
    );
    assert!(matches!(
        validate_gemstone_ior_milli_pure(MIN_GEMSTONE_IOR_MILLI - 1),
        Err(GemstoneBoundsError::IorOutOfBounds { .. })
    ));

    assert_eq!(clamp_abbe_number_pure(0), MIN_ABBE_NUMBER);
    assert_eq!(clamp_abbe_number_pure(u32::MAX), MAX_ABBE_NUMBER);
    assert!(matches!(
        validate_abbe_number_pure(MAX_ABBE_NUMBER + 1),
        Err(GemstoneBoundsError::AbbeNumberOutOfBounds { .. })
    ));

    assert_eq!(clamp_gem_bounces_pure(0), MIN_GEM_BOUNCES);
    assert_eq!(clamp_gem_bounces_pure(u32::MAX), MAX_GEM_BOUNCES);
    assert!(matches!(
        validate_gem_bounces_pure(MAX_GEM_BOUNCES + 1),
        Err(GemstoneBoundsError::BounceCapOutOfBounds { .. })
    ));

    let clamped = clamp_gemstone_optical_bounds_pure(GemstoneOpticalBounds {
        ior_milli: 0,
        abbe_number: u32::MAX,
        max_bounces: 99,
    });
    assert!(validate_gemstone_optical_bounds_pure(clamped).is_ok());
    assert!(default_profile_bounces_pure(true) <= default_profile_bounces_pure(false));
    assert_eq!(
        dispersion_spread_milli_pure(MIN_GEMSTONE_IOR_MILLI, DEFAULT_ABBE_NUMBER),
        0
    );
    assert!(dispersion_spread_milli_pure(DEFAULT_DIAMOND_IOR_MILLI, MIN_ABBE_NUMBER) > 0);
}

#[test]
fn cpu_ref_effective_absorption_and_optics_stay_finite() {
    // Regression guard: non-finite RGB channels must sanitize even when strength == 0.0.
    let abs = effective_absorption_rgb(
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [f32::NAN, -1.0, f32::INFINITY],
        [f32::NEG_INFINITY, f32::NAN, 0.5],
        0.0,
    );
    assert_eq!(abs, [0.0, 0.0, 0.0]);

    let blue_n = cauchy_ior(450.0, 2.38, 0.012);
    let red_n = cauchy_ior(650.0, 2.38, 0.012);
    assert!(blue_n > red_n);

    let crit = critical_angle_rad(2.417, 1.0);
    assert!(crit > 0.0 && crit < core::f32::consts::FRAC_PI_2);
    assert_eq!(
        fresnel_exact_dielectric((crit + 0.05).cos(), 2.417, 1.0),
        1.0
    );
    assert_eq!(
        fresnel_schlick_dielectric((crit + 0.05).cos(), 2.417, 1.0),
        1.0
    );

    let ldr = clamp_ldr_hue_preserving([4.0, 2.0, 1.0], 0.8);
    assert!(ldr.iter().all(|c| c.is_finite() && *c <= 0.8 + 1.0e-5));
    assert!((ldr[0] / ldr[1] - 2.0).abs() < 1.0e-5);
}

#[test]
fn intaglio_shader_mode_flags_and_uniform_validation_guards() {
    assert_eq!(
        IntaglioShaderMode::None.feature_tuple(),
        (false, false, false)
    );
    assert_eq!(
        IntaglioShaderMode::Front.feature_tuple(),
        (true, false, false)
    );
    assert_eq!(
        IntaglioShaderMode::Reverse.feature_tuple(),
        (true, true, false)
    );
    assert_eq!(
        IntaglioShaderMode::EssexCrystal.feature_tuple(),
        (true, true, true)
    );

    let mut bad = GemstonePlaneUniforms::default();
    bad.counts_and_bounces[0] = 200;
    assert!(matches!(
        bad.validate(),
        Err(GemstoneParamError::TooManyPlanes { .. })
    ));
}
