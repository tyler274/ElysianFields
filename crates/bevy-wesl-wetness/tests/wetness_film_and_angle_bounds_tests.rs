//! Integration tests for `bevy_wesl_wetness::wetness_film_and_angle_bounds`.

use bevy_wesl_wetness::{
    DEFAULT_CONTACT_ANGLE_DDEG, DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_FILM_THICKNESS_UM,
    DEFAULT_WET_ROUGHNESS_BPS, MAX_CONTACT_ANGLE_DDEG, MAX_FILM_THICKNESS_UM, MAX_ROUGHNESS_BPS,
    MAX_WETNESS_BPS, MIN_CONTACT_ANGLE_DDEG, MIN_FILM_THICKNESS_UM, MIN_ROUGHNESS_BPS,
    MIN_WETNESS_BPS, WETNESS_BOUNDS_KANI_HARNESS_COUNT, WetnessBoundsError, WetnessFilmBounds,
    WetnessShaderKind, clamp_contact_angle_ddeg_pure, clamp_film_thickness_um_pure,
    is_wetness_roughness_monotonic_pure, modulate_roughness_bps_pure, validate_contact_angle_ddeg,
    validate_film_thickness_um,
};

#[test]
fn exported_wetness_bounds_and_validators_match_spec() {
    assert_eq!(WETNESS_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_FILM_THICKNESS_UM, 0);
    assert_eq!(MAX_FILM_THICKNESS_UM, 2_000);
    assert_eq!(DEFAULT_FILM_THICKNESS_UM, 1_000);
    assert_eq!(MIN_CONTACT_ANGLE_DDEG, 0);
    assert_eq!(MAX_CONTACT_ANGLE_DDEG, 1_800);
    assert_eq!(DEFAULT_CONTACT_ANGLE_DDEG, 900);
    assert_eq!(MIN_WETNESS_BPS, 0);
    assert_eq!(MAX_WETNESS_BPS, 10_000);
    assert_eq!(MIN_ROUGHNESS_BPS, 250);
    assert_eq!(MAX_ROUGHNESS_BPS, 10_000);

    assert_eq!(clamp_film_thickness_um_pure(9_999), MAX_FILM_THICKNESS_UM);
    assert_eq!(clamp_contact_angle_ddeg_pure(9_999), MAX_CONTACT_ANGLE_DDEG);
    assert_eq!(
        validate_film_thickness_um(2_500),
        Err(WetnessBoundsError::FilmThicknessOutOfBounds {
            thickness_um: 2_500,
            min: MIN_FILM_THICKNESS_UM,
            max: MAX_FILM_THICKNESS_UM,
        })
    );
    assert_eq!(
        validate_contact_angle_ddeg(2_000),
        Err(WetnessBoundsError::ContactAngleOutOfBounds {
            angle_ddeg: 2_000,
            min: MIN_CONTACT_ANGLE_DDEG,
            max: MAX_CONTACT_ANGLE_DDEG,
        })
    );
}

#[test]
fn wetness_modulation_and_shader_kind_defaults_hold() {
    assert!(is_wetness_roughness_monotonic_pure(
        DEFAULT_DRY_ROUGHNESS_BPS,
        DEFAULT_WET_ROUGHNESS_BPS,
        1_000,
        9_000
    ));
    let dry = modulate_roughness_bps_pure(
        DEFAULT_DRY_ROUGHNESS_BPS,
        DEFAULT_WET_ROUGHNESS_BPS,
        MIN_WETNESS_BPS,
    );
    let mid =
        modulate_roughness_bps_pure(DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_WET_ROUGHNESS_BPS, 5_000);
    let wet = modulate_roughness_bps_pure(
        DEFAULT_DRY_ROUGHNESS_BPS,
        DEFAULT_WET_ROUGHNESS_BPS,
        MAX_WETNESS_BPS,
    );
    assert!(wet <= mid && mid <= dry);

    let skin = WetnessFilmBounds::for_shader_kind(WetnessShaderKind::CharacterWetness);
    let puddle = WetnessFilmBounds::for_shader_kind(WetnessShaderKind::WetGroundPuddles);
    let fx = WetnessFilmBounds::for_shader_kind(WetnessShaderKind::RainStreaksLightning);
    assert!(skin.is_valid() && puddle.is_valid() && fx.is_valid());
    assert_eq!(puddle.film_thickness_um(), MAX_FILM_THICKNESS_UM);
    assert_eq!(fx.film_thickness_um(), MIN_FILM_THICKNESS_UM);
}
