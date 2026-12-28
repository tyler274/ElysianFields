//! Integration QA for `bevy-raytraced-audio`: room solver RT60 / outdoor factor,
//! distance attenuation / propagation delay / air absorption / Doppler bounds,
//! and pure-integer spatial binaural ITD/ILD & energy conservation invariants.

#![forbid(unsafe_code)]

use bevy_raytraced_audio::{
    AUDIO_BPS_SCALE, AcousticRaytracer, AcousticScene, ListenerPose, MAX_HEADPHONE_ITD_US,
    MAX_ROOM_REFLECTION_BOUNCES, MAX_RT60_S, MIN_RT60_S, MaterialPreset, SPEED_OF_SOUND_MPS,
    SpatialAudioBoundsError, SpatialBinauralParams, Vec3, build_box_room, build_ground_plane,
    compute_air_absorption, compute_clamped_itd_us_pure, compute_distance_gain,
    compute_doppler_ratio, compute_propagation_delay_s, validate_spatial_binaural_room_params,
};

#[test]
fn room_solver_distinguishes_open_sky_small_room_and_cathedral_acoustics() {
    let tracer = AcousticRaytracer::with_defaults();
    let listener = ListenerPose::new(
        Vec3::new(0.0, 1.6, 0.0),
        Vec3::FORWARD,
        Vec3::UP,
        Vec3::ZERO,
    );

    let open = tracer.probe_room(&AcousticScene::empty(), listener.position);
    assert!((open.outdoor_factor - 1.0).abs() < 1e-4);
    assert!(open.rt60_s.low >= MIN_RT60_S && open.rt60_s.low <= MAX_RT60_S);

    let ground_scene = AcousticScene::from_mesh(build_ground_plane(
        Vec3::ZERO,
        200.0,
        200.0,
        MaterialPreset::Stone.id(),
        1,
    ));
    let ground = tracer.probe_room(&ground_scene, listener.position);
    assert!(ground.outdoor_factor > 0.4 && ground.outdoor_factor < 0.65);

    let small_scene = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(4.0, 3.0, 4.0),
        MaterialPreset::Stone.id(),
        1,
    ));
    let cathedral_scene = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(20.0, 12.0, 16.0),
        MaterialPreset::Stone.id(),
        1,
    ));
    let carpet_scene = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(8.0, 4.0, 8.0),
        MaterialPreset::Carpet.id(),
        1,
    ));
    let stone_mid_scene = AcousticScene::from_mesh(build_box_room(
        Vec3::ZERO,
        Vec3::new(8.0, 4.0, 8.0),
        MaterialPreset::Stone.id(),
        1,
    ));

    let small = tracer.probe_room(&small_scene, Vec3::ZERO);
    let cathedral = tracer.probe_room(&cathedral_scene, Vec3::ZERO);
    let carpet = tracer.probe_room(&carpet_scene, Vec3::ZERO);
    let stone_mid = tracer.probe_room(&stone_mid_scene, Vec3::ZERO);

    assert!(small.outdoor_factor < 1e-3);
    assert!(cathedral.outdoor_factor < 1e-3);
    assert!(cathedral.room_volume_m3 > small.room_volume_m3 * 10.0);
    assert!(cathedral.rt60_s.high > small.rt60_s.high);
    assert!(carpet.rt60_s.high < stone_mid.rt60_s.high);
}

#[test]
fn distance_attenuation_propagation_delay_air_absorption_and_doppler_stay_bounded() {
    // Distance attenuation is finite, in [0.0, 1.0], and strictly non-increasing.
    let mut prev_gain = f32::INFINITY;
    for d in [0.0_f32, 1.0, 5.0, 20.0, 80.0, 320.0] {
        let gain = compute_distance_gain(d, 1.0);
        assert!(gain.is_finite() && (0.0..=1.0).contains(&gain));
        assert!(gain <= prev_gain + 1e-6);
        prev_gain = gain;
    }

    // Propagation delay scales linearly at SPEED_OF_SOUND_MPS (343 m/s).
    let d_near = compute_propagation_delay_s(85.75);
    let d_mid = compute_propagation_delay_s(SPEED_OF_SOUND_MPS);
    let d_far = compute_propagation_delay_s(SPEED_OF_SOUND_MPS * 3.0);
    assert!(d_near < d_mid && d_mid < d_far);
    assert!((d_mid - 1.0).abs() < 1e-4);
    assert!((d_far - 3.0).abs() < 1e-4);

    // Air absorption decays high frequencies faster than low frequencies with distance.
    let near_air = compute_air_absorption(2.0);
    let far_air = compute_air_absorption(100.0);
    for (n, f) in [
        (near_air.low, far_air.low),
        (near_air.mid, far_air.mid),
        (near_air.high, far_air.high),
    ] {
        assert!(n.is_finite() && f.is_finite());
        assert!((0.0..=1.0).contains(&n) && (0.0..=1.0).contains(&f));
        assert!(f <= n + 1e-6);
    }
    assert!(far_air.high <= far_air.low + 1e-6);

    // Doppler shift approaches > 1.0, recedes < 1.0, and stays finite on zero velocity.
    let emitter_pos = Vec3::new(10.0, 0.0, 0.0);
    let static_ratio = compute_doppler_ratio(emitter_pos, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    let approach_ratio = compute_doppler_ratio(
        emitter_pos,
        Vec3::new(-34.3, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::ZERO,
    );
    let recede_ratio = compute_doppler_ratio(
        emitter_pos,
        Vec3::new(34.3, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::ZERO,
    );
    assert!((static_ratio - 1.0).abs() < 1e-5);
    assert!(approach_ratio.is_finite() && approach_ratio > 1.0);
    assert!(recede_ratio.is_finite() && recede_ratio < 1.0);
}

#[test]
fn spatial_binaural_room_bounds_conserve_energy_and_fail_closed() {
    let valid = SpatialBinauralParams {
        itd_us: 380,
        ild_bps: 4_500,
        bounce_count: 4,
        absorption_bps: 3_000,
        reflection_bps: 5_500,
        incident_energy_units: 250_007,
    };
    let split = validate_spatial_binaural_room_params(&valid).expect("valid spatial params");
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        split.incident_units
    );

    assert_eq!(compute_clamped_itd_us_pure(0), 0);
    assert_eq!(compute_clamped_itd_us_pure(90_000), MAX_HEADPHONE_ITD_US);
    assert_eq!(compute_clamped_itd_us_pure(u32::MAX), MAX_HEADPHONE_ITD_US);

    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            itd_us: MAX_HEADPHONE_ITD_US + 1,
            ..valid
        }),
        Err(SpatialAudioBoundsError::ItdOutOfBounds {
            itd_us: MAX_HEADPHONE_ITD_US + 1,
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            ild_bps: AUDIO_BPS_SCALE + 1,
            ..valid
        }),
        Err(SpatialAudioBoundsError::IldOutOfBounds {
            ild_bps: AUDIO_BPS_SCALE + 1,
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            bounce_count: MAX_ROOM_REFLECTION_BOUNCES + 1,
            ..valid
        }),
        Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: MAX_ROOM_REFLECTION_BOUNCES + 1,
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            absorption_bps: 6_000,
            reflection_bps: 6_000,
            ..valid
        }),
        Err(SpatialAudioBoundsError::EnergyConservationViolated {
            reflected_bps: 6_000,
            absorbed_bps: 6_000,
        })
    );
}
