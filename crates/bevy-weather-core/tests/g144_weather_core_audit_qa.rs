#![forbid(unsafe_code)]

//! G144 QA verifying non-finite atmosphere/wetness sanitization, acoustic
//! thunder delay bounds, and mass-conserving runoff/drying invariants.

use bevy_weather_core::{
    AtmosphereSyncConfig, CharacterWetnessState, MAX_THUNDER_DISTANCE_M, MAX_WETNESS_BPS,
    WeatherBoundsError, WeatherParameters, compute_fog_color, compute_sun_illuminance,
    compute_thunder_delay_ms, compute_thunder_delay_ms_clamped,
    compute_volumetric_ambient_intensity, conservative_runoff_bps, dry_step_monotone_bps,
    speed_of_sound_from_temp_c,
};

#[test]
fn atmosphere_and_wetness_sanitize_nan_and_inf_inputs() {
    let params = WeatherParameters {
        rain_intensity: f32::NAN,
        snow_intensity: f32::INFINITY,
        ash_intensity: f32::NEG_INFINITY,
        fog_density: f32::NAN,
        ambient_lux: f32::INFINITY,
        cloud_coverage: f32::NAN,
        sun_color_rgb: [f32::NAN, f32::INFINITY, -5.0],
        ..WeatherParameters::default()
    };
    let cfg = AtmosphereSyncConfig {
        sun_intensity_scale: f32::NAN,
        max_flash_lux: f32::INFINITY,
        ..AtmosphereSyncConfig::default()
    };

    let fog = compute_fog_color(&params, f32::NAN);
    assert!(fog.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
    let lux = compute_sun_illuminance(&params, f32::INFINITY, &cfg);
    assert!(lux.is_finite() && lux >= 0.0);
    let vol = compute_volumetric_ambient_intensity(&params, f32::NEG_INFINITY);
    assert!(vol.is_finite() && vol >= 0.0);

    let wet = CharacterWetnessState {
        sky_occlusion: f32::NAN,
        face_exposure_mask: f32::INFINITY,
        face_wetness: -2.0,
        shoulder_wetness: 5.0,
        upper_chest_wetness: f32::NAN,
        clavicle_pool: f32::INFINITY,
        cleavage_channel_flux: f32::NEG_INFINITY,
        bodice_wicking_level: 2.0,
        skirt_hem_wetness: -1.0,
        ground_puddle_wetness: f32::NAN,
    }
    .sanitized();
    for v in [
        wet.sky_occlusion,
        wet.face_exposure_mask,
        wet.face_wetness,
        wet.shoulder_wetness,
        wet.upper_chest_wetness,
        wet.clavicle_pool,
        wet.cleavage_channel_flux,
        wet.bodice_wicking_level,
        wet.skirt_hem_wetness,
        wet.ground_puddle_wetness,
    ] {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}

#[test]
fn thunder_delay_and_wetness_runoff_conserve_bounds() {
    assert_eq!(speed_of_sound_from_temp_c(20), 343);
    assert_eq!(compute_thunder_delay_ms(343, 343), Ok(1_000));
    assert!(matches!(
        compute_thunder_delay_ms(100, 0),
        Err(WeatherBoundsError::InvalidSpeedOfSound { speed_m_s: 0 })
    ));
    assert!(matches!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(WeatherBoundsError::DistanceOutOfBounds { .. })
    ));
    assert_eq!(
        compute_thunder_delay_ms_clamped(u64::MAX, 20),
        compute_thunder_delay_ms_clamped(MAX_THUNDER_DISTANCE_M, 20)
    );

    let (src, dst, moved) = conservative_runoff_bps(8_000, 7_000, 5_000);
    assert_eq!(moved, 3_000);
    assert_eq!(src + dst, 15_000);
    assert!(dst <= MAX_WETNESS_BPS);

    let (next, evap) = dry_step_monotone_bps(4_000, 10_000);
    assert_eq!((next, evap), (0, 4_000));
}
