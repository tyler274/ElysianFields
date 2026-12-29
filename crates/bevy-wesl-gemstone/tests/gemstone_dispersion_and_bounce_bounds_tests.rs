//! Integration tests for milli-IOR clamping, Abbe dispersion number bounds,
//! and internal reflection bounce caps in `bevy-wesl-gemstone`.

use bevy_wesl_gemstone::{
    DEFAULT_ABBE_NUMBER, DEFAULT_DESKTOP_BOUNCES, DEFAULT_DIAMOND_IOR_MILLI,
    DEFAULT_WEBGL2_BOUNCES, GEMSTONE_BOUNDS_KANI_HARNESS_COUNT, GemstoneBoundsError,
    GemstoneOpticalBounds, MAX_ABBE_NUMBER, MAX_GEM_BOUNCES, MAX_GEMSTONE_IOR_MILLI,
    MIN_ABBE_NUMBER, MIN_GEM_BOUNCES, MIN_GEMSTONE_IOR_MILLI, clamp_abbe_number_pure,
    clamp_gem_bounces_pure, clamp_gemstone_ior_milli_pure, clamp_gemstone_optical_bounds_pure,
    default_profile_bounces_pure, dispersion_spread_milli_pure, validate_abbe_number_pure,
    validate_gem_bounces_pure, validate_gemstone_ior_milli_pure,
    validate_gemstone_optical_bounds_pure,
};

#[test]
fn ior_abbe_and_dispersion_bounds_hold() {
    assert_eq!(GEMSTONE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_gemstone_ior_milli_pure(0), MIN_GEMSTONE_IOR_MILLI);
    assert_eq!(
        clamp_gemstone_ior_milli_pure(DEFAULT_DIAMOND_IOR_MILLI),
        DEFAULT_DIAMOND_IOR_MILLI
    );
    assert_eq!(
        clamp_gemstone_ior_milli_pure(u32::MAX),
        MAX_GEMSTONE_IOR_MILLI
    );
    assert_eq!(
        validate_gemstone_ior_milli_pure(999),
        Err(GemstoneBoundsError::IorOutOfBounds { ior_milli: 999 })
    );

    assert_eq!(clamp_abbe_number_pure(0), MIN_ABBE_NUMBER);
    assert_eq!(
        clamp_abbe_number_pure(DEFAULT_ABBE_NUMBER),
        DEFAULT_ABBE_NUMBER
    );
    assert_eq!(clamp_abbe_number_pure(u32::MAX), MAX_ABBE_NUMBER);
    assert_eq!(
        validate_abbe_number_pure(101),
        Err(GemstoneBoundsError::AbbeNumberOutOfBounds { abbe_number: 101 })
    );

    assert_eq!(dispersion_spread_milli_pure(1_000, 55), 0);
    assert_eq!(dispersion_spread_milli_pure(3_000, 10), 200);
    assert_eq!(dispersion_spread_milli_pure(2_417, 55), 25);
}

#[test]
fn bounce_caps_and_bundle_validation_fail_closed() {
    assert_eq!(clamp_gem_bounces_pure(0), MIN_GEM_BOUNCES);
    assert_eq!(clamp_gem_bounces_pure(u32::MAX), MAX_GEM_BOUNCES);
    assert_eq!(
        validate_gem_bounces_pure(0),
        Err(GemstoneBoundsError::BounceCapOutOfBounds { bounces: 0 })
    );
    assert_eq!(
        validate_gem_bounces_pure(MAX_GEM_BOUNCES + 1),
        Err(GemstoneBoundsError::BounceCapOutOfBounds {
            bounces: MAX_GEM_BOUNCES + 1,
        })
    );
    assert_eq!(default_profile_bounces_pure(true), DEFAULT_WEBGL2_BOUNCES);
    assert_eq!(default_profile_bounces_pure(false), DEFAULT_DESKTOP_BOUNCES);

    let default_bounds = GemstoneOpticalBounds::default();
    assert_eq!(
        validate_gemstone_optical_bounds_pure(default_bounds),
        Ok(default_bounds)
    );
    let clamped = clamp_gemstone_optical_bounds_pure(GemstoneOpticalBounds {
        ior_milli: 500,
        abbe_number: 500,
        max_bounces: 99,
    });
    assert_eq!(
        clamped,
        GemstoneOpticalBounds {
            ior_milli: MIN_GEMSTONE_IOR_MILLI,
            abbe_number: MAX_ABBE_NUMBER,
            max_bounces: MAX_GEM_BOUNCES,
        }
    );
    assert_eq!(validate_gemstone_optical_bounds_pure(clamped), Ok(clamped));
}
