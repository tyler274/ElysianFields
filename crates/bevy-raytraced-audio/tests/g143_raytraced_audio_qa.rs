//! G143 QA tests for `bevy-raytraced-audio` path delay clamping, attenuation,
//! Doppler/muffle/RT60 `NaN`/`Inf` safety, and integer binaural energy bounds.

#![forbid(unsafe_code)]

use bevy_raytraced_audio::math::{Aabb, Ray, Vec3};
use bevy_raytraced_audio::spatial_binaural_room_bounds::{
    AUDIO_BPS_SCALE, MAX_HEADPHONE_ITD_US, MAX_ROOM_REFLECTION_BOUNCES, SpatialAudioBoundsError,
    SpatialBinauralParams, compute_acoustic_energy_split_pure, compute_clamped_itd_us_pure,
    validate_spatial_binaural_room_params,
};
use bevy_raytraced_audio::tracer::{
    MAX_DOPPLER_RATIO, MAX_MUFFLE_CUTOFF_HZ, MAX_RT60_S, MAX_TRACE_DISTANCE_M, MIN_DOPPLER_RATIO,
    MIN_MUFFLE_CUTOFF_HZ, MIN_RT60_S, SPEED_OF_SOUND_MPS, compute_air_absorption,
    compute_distance_gain, compute_doppler_ratio, compute_eyring_rt60_band,
    compute_muffle_cutoff_from_loss, compute_outdoor_factor, compute_propagation_delay_s,
};

#[test]
fn propagation_delay_distance_gain_and_air_absorption_bounds() {
    assert!((compute_propagation_delay_s(343.0) - 1.0).abs() < 1.0e-5);
    assert_eq!(compute_propagation_delay_s(-50.0), 0.0);
    assert_eq!(compute_propagation_delay_s(f32::NAN), 0.0);
    assert_eq!(compute_propagation_delay_s(f32::INFINITY), 0.0);
    assert!(
        (compute_propagation_delay_s(1.0e9) - (MAX_TRACE_DISTANCE_M / SPEED_OF_SOUND_MPS)).abs()
            < 1.0e-3
    );

    let g_near = compute_distance_gain(1.0, 1.0);
    let g_far = compute_distance_gain(20.0, 1.0);
    let g_nan = compute_distance_gain(f32::NAN, f32::INFINITY);
    assert_eq!(g_near, 1.0);
    assert!(g_far < g_near && g_far > 0.0);
    assert!(g_nan.is_finite() && (0.0..=1.0).contains(&g_nan));

    let air_near = compute_air_absorption(1.0);
    let air_far = compute_air_absorption(500.0);
    let air_bad = compute_air_absorption(f32::NAN);
    assert!(air_far.high <= air_near.high);
    assert!(air_far.high <= air_far.low);
    assert!(air_bad.low.is_finite() && (0.0..=1.0).contains(&air_bad.low));
}

#[test]
fn doppler_muffle_rt60_and_ray_aabb_sanitize_non_finite_inputs() {
    let dop_nan = compute_doppler_ratio(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(f32::INFINITY, f32::NEG_INFINITY, 0.0),
        Vec3::ZERO,
        Vec3::new(f32::NAN, 0.0, 0.0),
    );
    assert_eq!(dop_nan, 1.0);

    let dop_fast = compute_doppler_ratio(
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(-1.0e6, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(1.0e6, 0.0, 0.0),
    );
    assert!((MIN_DOPPLER_RATIO..=MAX_DOPPLER_RATIO).contains(&dop_fast));

    assert_eq!(compute_muffle_cutoff_from_loss(0.0), MAX_MUFFLE_CUTOFF_HZ);
    assert_eq!(compute_muffle_cutoff_from_loss(1.0), MIN_MUFFLE_CUTOFF_HZ);
    let muffle_bad = compute_muffle_cutoff_from_loss(f32::NAN);
    assert!((MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&muffle_bad));

    let rt_bad = compute_eyring_rt60_band(f32::INFINITY, f32::NAN, f32::NEG_INFINITY);
    assert!((MIN_RT60_S..=MAX_RT60_S).contains(&rt_bad));
    assert_eq!(compute_outdoor_factor(10, 0), 1.0);

    let empty = Aabb::empty();
    let ray = Ray::new(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::ZERO);
    assert!(empty.intersect_ray(ray, 100.0).is_none());
    assert!(ray.origin.is_finite() && ray.dir.is_finite());
}

#[test]
fn binaural_itd_ild_bounce_and_energy_conservation_guards() {
    assert_eq!(compute_clamped_itd_us_pure(u32::MAX), MAX_HEADPHONE_ITD_US);
    assert_eq!(compute_clamped_itd_us_pure(0), 0);

    let valid = SpatialBinauralParams {
        itd_us: 450,
        ild_bps: 3_200,
        bounce_count: MAX_ROOM_REFLECTION_BOUNCES,
        absorption_bps: 4_000,
        reflection_bps: 4_500,
        incident_energy_units: 1_000_000,
    };
    let split = validate_spatial_binaural_room_params(&valid).expect("valid params");
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        valid.incident_energy_units
    );

    assert!(compute_acoustic_energy_split_pure(1000, 6_000, 5_000).is_none());
    let mut bad_itd = valid;
    bad_itd.itd_us = MAX_HEADPHONE_ITD_US + 1;
    assert!(matches!(
        validate_spatial_binaural_room_params(&bad_itd),
        Err(SpatialAudioBoundsError::ItdOutOfBounds { .. })
    ));
    let mut bad_ild = valid;
    bad_ild.ild_bps = AUDIO_BPS_SCALE + 1;
    assert!(matches!(
        validate_spatial_binaural_room_params(&bad_ild),
        Err(SpatialAudioBoundsError::IldOutOfBounds { .. })
    ));
}
