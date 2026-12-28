//! G142.14 QA regression suite for `bevy-raytraced-audio`.
//!
//! Covers azimuth ITD mapping bounds, spatial binaural validation rejections,
//! distance attenuation monotonicity, non-finite source/listener pose guards,
//! room reverb/occlusion bounds, and deterministic multi-emitter frame tracing.

#![forbid(unsafe_code)]

use bevy_raytraced_audio::{
    AUDIO_BPS_SCALE, AcousticRaytracer, AcousticScene, EmitterPose, ListenerPose, MAX_AZIMUTH_MDEG,
    MAX_HEADPHONE_ITD_US, MAX_ROOM_REFLECTION_BOUNCES, MAX_RT60_S, MIN_RT60_S, MaterialPreset,
    SpatialAudioBoundsError, SpatialBinauralParams, Vec3, build_box_room,
    compute_acoustic_energy_split_pure, compute_clamped_itd_us_pure, compute_distance_gain,
    compute_doppler_ratio, compute_propagation_delay_s, validate_spatial_binaural_room_params,
};

#[test]
fn azimuth_itd_and_spatial_binaural_validation_reject_out_of_bounds() {
    assert_eq!(compute_clamped_itd_us_pure(0), 0);
    assert_eq!(
        compute_clamped_itd_us_pure(MAX_AZIMUTH_MDEG),
        MAX_HEADPHONE_ITD_US
    );
    assert_eq!(compute_clamped_itd_us_pure(u32::MAX), MAX_HEADPHONE_ITD_US);

    let mid = compute_clamped_itd_us_pure(MAX_AZIMUTH_MDEG / 2);
    assert!(mid > 0 && mid < MAX_HEADPHONE_ITD_US);

    let valid = SpatialBinauralParams {
        itd_us: mid,
        ild_bps: 3_500,
        bounce_count: 4,
        absorption_bps: 2_500,
        reflection_bps: 6_000,
        incident_energy_units: 100_000,
    };
    let split = validate_spatial_binaural_room_params(&valid).expect("valid spatial params");
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        split.incident_units
    );

    let mut bad_itd = valid;
    bad_itd.itd_us = MAX_HEADPHONE_ITD_US + 1;
    assert_eq!(
        validate_spatial_binaural_room_params(&bad_itd),
        Err(SpatialAudioBoundsError::ItdOutOfBounds {
            itd_us: MAX_HEADPHONE_ITD_US + 1
        })
    );

    let mut bad_ild = valid;
    bad_ild.ild_bps = AUDIO_BPS_SCALE + 1;
    assert_eq!(
        validate_spatial_binaural_room_params(&bad_ild),
        Err(SpatialAudioBoundsError::IldOutOfBounds {
            ild_bps: AUDIO_BPS_SCALE + 1
        })
    );

    let mut bad_bounce = valid;
    bad_bounce.bounce_count = MAX_ROOM_REFLECTION_BOUNCES + 1;
    assert_eq!(
        validate_spatial_binaural_room_params(&bad_bounce),
        Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: MAX_ROOM_REFLECTION_BOUNCES + 1
        })
    );

    let mut bad_energy = valid;
    bad_energy.reflection_bps = 7_000;
    bad_energy.absorption_bps = 4_000;
    assert_eq!(
        validate_spatial_binaural_room_params(&bad_energy),
        Err(SpatialAudioBoundsError::EnergyConservationViolated {
            reflected_bps: 7_000,
            absorbed_bps: 4_000,
        })
    );

    assert!(compute_acoustic_energy_split_pure(u64::MAX, 5_000, 5_001).is_none());
    let max_split = compute_acoustic_energy_split_pure(u64::MAX, 3_000, 4_000)
        .expect("u64::MAX energy split conserves without overflow");
    assert_eq!(
        max_split
            .reflected_units
            .checked_add(max_split.absorbed_units)
            .and_then(|v| v.checked_add(max_split.transmitted_units)),
        Some(u64::MAX)
    );
}

#[test]
fn distance_attenuation_delay_and_doppler_sanitize_non_finite_inputs() {
    let mut prev = f32::INFINITY;
    for d in [0.0_f32, 1.0, 2.0, 10.0, 50.0, 200.0] {
        let g = compute_distance_gain(d, 1.0);
        assert!(g.is_finite() && (0.0..=1.0).contains(&g));
        assert!(g <= prev);
        prev = g;
    }

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0] {
        let g = compute_distance_gain(bad, 1.0);
        assert!(g.is_finite() && (0.0..=1.0).contains(&g));
        let delay = compute_propagation_delay_s(bad);
        assert!(delay.is_finite() && delay >= 0.0);
    }

    let doppler_bad = compute_doppler_ratio(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -5.0),
        Vec3::new(1000.0, 0.0, 0.0),
    );
    assert!(doppler_bad.is_finite() && doppler_bad > 0.0);
}

#[test]
fn room_frame_tracing_is_deterministic_and_handles_non_finite_poses() {
    let room = build_box_room(
        Vec3::ZERO,
        Vec3::new(8.0, 4.0, 8.0),
        MaterialPreset::Stone.id(),
        1,
    );
    let scene = AcousticScene::from_mesh(room);
    let tracer = AcousticRaytracer::with_defaults();

    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.5, 2.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );
    let emitters = [
        EmitterPose::new(10, Vec3::new(-2.0, 1.5, -1.5)),
        EmitterPose::new(20, Vec3::new(2.0, 1.5, 0.5)),
    ];

    let fa = tracer.trace_frame(&scene, listener, &emitters);
    let fb = tracer.trace_frame(&scene, listener, &emitters);
    assert_eq!(fa.emitters.len(), 2);
    assert_eq!(fa.emitters, fb.emitters);
    assert_eq!(fa.room, fb.room);
    assert!((MIN_RT60_S..=MAX_RT60_S).contains(&fa.room.rt60_s.low));
    assert!((MIN_RT60_S..=MAX_RT60_S).contains(&fa.room.rt60_s.mid));
    assert!((MIN_RT60_S..=MAX_RT60_S).contains(&fa.room.rt60_s.high));

    let bad_listener = ListenerPose::new(
        Vec3::new(f32::NAN, f32::INFINITY, -f32::INFINITY),
        Vec3::ZERO,
        Vec3::new(0.0, f32::NAN, 0.0),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
    );
    let bad_emitters = [EmitterPose::new(
        99,
        Vec3::new(f32::INFINITY, f32::NAN, 0.0),
    )];
    let safe = tracer.trace_frame(&scene, bad_listener, &bad_emitters);
    assert_eq!(safe.emitters.len(), 1);
    assert!(safe.emitters[0].occlusion_factor.is_finite());
    assert!(safe.emitters[0].propagation_delay_s.is_finite());
    assert!(safe.emitters[0].doppler_ratio.is_finite());
    assert!(safe.emitters[0].muffle_cutoff_hz.is_finite());
}
