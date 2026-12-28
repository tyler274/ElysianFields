#![forbid(unsafe_code)]
//! G144.17 QA suite for `bevy-raytraced-audio`: ray bounce / room-reverb bounds,
//! non-finite DSP/gain guards, speed-of-sound propagation delay, and acoustic
//! energy conservation invariants.

use bevy_raytraced_audio::tracer::{MAX_DOPPLER_RATIO, MIN_DOPPLER_RATIO};
use bevy_raytraced_audio::{
    AUDIO_BPS_SCALE, AcousticBands, AcousticConfig, AcousticRaytracer, MAX_EARLY_REFLECTION_TAPS,
    MAX_HEADPHONE_ITD_US, MAX_MUFFLE_CUTOFF_HZ, MAX_ROOM_REFLECTION_BOUNCES, MAX_RT60_S,
    MAX_TRACE_DISTANCE_M, MIN_MUFFLE_CUTOFF_HZ, MIN_RT60_S, SPEED_OF_SOUND_MPS,
    SpatialAudioBoundsError, SpatialBinauralParams, Vec3, compute_acoustic_energy_split_pure,
    compute_air_absorption, compute_clamped_itd_us_pure, compute_distance_gain,
    compute_doppler_ratio, compute_eyring_rt60_band, compute_muffle_cutoff_from_loss,
    compute_outdoor_factor, compute_propagation_delay_s, validate_spatial_binaural_room_params,
};

#[test]
fn raytracer_physics_helpers_sanitize_non_finite_and_bound_outputs() {
    assert_eq!(compute_propagation_delay_s(-5.0), 0.0);
    assert_eq!(compute_propagation_delay_s(f32::NAN), 0.0);
    assert_eq!(compute_propagation_delay_s(f32::INFINITY), 0.0);
    assert!((compute_propagation_delay_s(SPEED_OF_SOUND_MPS) - 1.0).abs() < 1e-5);
    assert!((compute_propagation_delay_s(SPEED_OF_SOUND_MPS * 2.0) - 2.0).abs() < 1e-5);

    for extreme in [-10.0_f32, 0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let dg = compute_distance_gain(extreme, f32::NAN);
        assert!(dg.is_finite() && (0.0..=1.0).contains(&dg));
        let air = compute_air_absorption(extreme);
        assert!(air.low.is_finite() && (0.0..=1.0).contains(&air.low));
        assert!(air.mid.is_finite() && (0.0..=1.0).contains(&air.mid));
        assert!(air.high.is_finite() && (0.0..=1.0).contains(&air.high));
        let cutoff = compute_muffle_cutoff_from_loss(extreme);
        assert!(
            cutoff.is_finite() && (MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&cutoff)
        );
        let rt60 = compute_eyring_rt60_band(extreme, extreme, extreme);
        assert!(rt60.is_finite() && (MIN_RT60_S..=MAX_RT60_S).contains(&rt60));
    }

    let doppler_bad = compute_doppler_ratio(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(1e9, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(f32::INFINITY, 0.0, 0.0),
    );
    assert!(
        doppler_bad.is_finite() && (MIN_DOPPLER_RATIO..=MAX_DOPPLER_RATIO).contains(&doppler_bad)
    );
    assert_eq!(compute_outdoor_factor(100, 0), 1.0);
    assert_eq!(compute_outdoor_factor(500, 100), 1.0);
}

#[test]
fn config_validation_and_integer_energy_conservation_fail_closed() {
    let mut cfg = AcousticConfig {
        max_bounces: 5,
        ..Default::default()
    };
    assert!(AcousticRaytracer::new(cfg).is_err());

    cfg = AcousticConfig {
        max_early_taps: MAX_EARLY_REFLECTION_TAPS + 1,
        ..Default::default()
    };
    assert!(AcousticRaytracer::new(cfg).is_err());

    cfg = AcousticConfig {
        max_distance_m: MAX_TRACE_DISTANCE_M + 1.0,
        ..Default::default()
    };
    assert!(AcousticRaytracer::new(cfg).is_err());

    assert!(compute_clamped_itd_us_pure(u32::MAX) <= MAX_HEADPHONE_ITD_US);
    assert!(compute_acoustic_energy_split_pure(1_000, 6_000, 5_000).is_none());

    let bad = SpatialBinauralParams {
        itd_us: MAX_HEADPHONE_ITD_US,
        ild_bps: AUDIO_BPS_SCALE,
        bounce_count: MAX_ROOM_REFLECTION_BOUNCES + 1,
        absorption_bps: 3_000,
        reflection_bps: 4_000,
        incident_energy_units: 10_000,
    };
    assert_eq!(
        validate_spatial_binaural_room_params(&bad),
        Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: MAX_ROOM_REFLECTION_BOUNCES + 1
        })
    );

    let ok = SpatialBinauralParams {
        bounce_count: MAX_ROOM_REFLECTION_BOUNCES,
        ..bad
    };
    let split = validate_spatial_binaural_room_params(&ok).expect("valid split");
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        split.incident_units
    );
    let _ = AcousticBands::ONE;
}
