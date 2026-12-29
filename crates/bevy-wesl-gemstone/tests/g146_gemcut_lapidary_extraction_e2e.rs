#![forbid(unsafe_code)]
//! G146 gemstone dispersion, IOR, and bounce-depth clamping E2E suite for
//! `bevy-wesl-gemstone`.

use bevy_wesl_gemstone::{
    MAX_ABBE_NUMBER, MAX_GEM_BOUNCES, MAX_GEMSTONE_IOR_MILLI, MIN_ABBE_NUMBER, MIN_GEM_BOUNCES,
    MIN_GEMSTONE_IOR_MILLI, clamp_abbe_number_pure, clamp_gem_bounces_pure,
    clamp_gemstone_ior_milli_pure, dispersion_spread_milli_pure,
};

#[test]
fn g146_gemstone_optics_bounds_clamp_extremes_and_stay_deterministic() {
    assert_eq!(clamp_gemstone_ior_milli_pure(0), MIN_GEMSTONE_IOR_MILLI);
    assert_eq!(
        clamp_gemstone_ior_milli_pure(u32::MAX),
        MAX_GEMSTONE_IOR_MILLI
    );
    assert_eq!(clamp_abbe_number_pure(0), MIN_ABBE_NUMBER);
    assert_eq!(clamp_abbe_number_pure(u32::MAX), MAX_ABBE_NUMBER);
    assert_eq!(clamp_gem_bounces_pure(0), MIN_GEM_BOUNCES);
    assert_eq!(clamp_gem_bounces_pure(u32::MAX), MAX_GEM_BOUNCES);

    let spread_low_abbe = dispersion_spread_milli_pure(2_417, 55);
    let spread_high_abbe = dispersion_spread_milli_pure(2_417, 15);
    assert!(spread_high_abbe >= spread_low_abbe);
}
