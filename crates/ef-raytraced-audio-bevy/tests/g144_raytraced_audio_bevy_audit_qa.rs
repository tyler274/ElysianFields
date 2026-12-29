#![forbid(unsafe_code)]
//! G144.17 QA suite for `ef-raytraced-audio-bevy`: 343 m/s thunder delay invariants,
//! non-finite weather coupling sanitization, and integer bounce/absorption bounds.

use bevy_raytraced_audio::AcousticBands;
use bevy_weather_core::WeatherParameters;
use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, MAX_BOUNCE_DEPTH, PendingThunderQueue, RoomAcoustics,
    SPEED_OF_SOUND_MPS, WeatherAudioCouplingState, apply_weather_coupling_to_params,
    attenuate_multi_bounce_energy_pure, clamp_absorption_bps_pure, clamp_bounce_depth_pure,
    compute_weather_audio_coupling, reflect_energy_bps_pure, schedule_thunder_from_bolt_world_pos,
    validate_absorption_bps_pure, validate_bounce_depth_pure,
};

#[test]
fn thunder_queue_honors_343_mps_and_sanitizes_non_finite_inputs() {
    let mut queue = PendingThunderQueue::new();
    let entry_1s = queue.schedule_thunder_from_bolt_world_pos(
        [0.0, 0.0, -SPEED_OF_SOUND_MPS],
        [0.0, 0.0, 0.0],
        0.9,
        true,
    );
    assert!(entry_1s.visual_flash_triggered);
    assert!((entry_1s.total_delay_s - 1.0).abs() < 1e-4);

    // Non-finite dt must not fire or corrupt remaining_s.
    assert!(queue.tick(f32::NAN).is_empty());
    assert!(queue.tick(f32::NEG_INFINITY).is_empty());
    assert!(queue.tick(-0.5).is_empty());
    assert!(queue.tick(0.5).is_empty());
    let fired = queue.tick(0.5);
    assert_eq!(fired.len(), 1);
    assert!(fired[0].reduced_motion);
    assert!(fired[0].spatial_params.muffle_cutoff_hz <= 1_250.0);

    // Non-finite bolt/intensity values stay finite.
    let bad = schedule_thunder_from_bolt_world_pos(
        [f32::NAN, f32::INFINITY, -10.0],
        [0.0, 0.0, 0.0],
        f32::NAN,
        false,
    );
    assert!(bad.distance_m.is_finite() && bad.total_delay_s.is_finite());
    assert!(bad.intensity.is_finite() && bad.pan.is_finite());
}

#[test]
fn weather_coupling_and_bounce_bounds_stay_finite_and_monotonic() {
    let nan_weather = WeatherParameters {
        rain_intensity: f32::NAN,
        snow_intensity: f32::INFINITY,
        ash_intensity: f32::NEG_INFINITY,
        fog_density: f32::NAN,
        wind_vec: [f32::NAN, f32::INFINITY, 0.0],
        ..Default::default()
    };
    let room = RoomAcoustics {
        room_volume_m3: f32::NAN,
        mean_free_path_m: 1.0,
        rt60_s: AcousticBands::new(f32::NAN, 1.5, f32::INFINITY),
        avg_absorption: AcousticBands::uniform(0.5),
        outdoor_factor: f32::NAN,
        hit_fraction: 0.5,
    };
    let state: WeatherAudioCouplingState = compute_weather_audio_coupling(&nan_weather, &room);
    assert!(state.rain_gain.is_finite() && state.wind_gain.is_finite());
    assert!(state.rain_muffle_cutoff_hz.is_finite());
    assert!(
        state
            .reverb_rt60_s
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
    );
    assert!(state.room_volume_m3.is_finite());

    let mut params = bevy_binaural_dsp::SpatialDspParams {
        direction_local: [0.0, 0.0, -1.0],
        direct_gain: [f32::NAN, 1.0, f32::INFINITY],
        muffle_cutoff_hz: f32::NAN,
        propagation_delay_s: 0.0,
        doppler_ratio: 1.0,
        early_taps: Vec::new(),
        rt60_s: [0.5, 0.5, 0.5],
        room_volume_m3: 100.0,
        outdoor_factor: 0.5,
    };
    apply_weather_coupling_to_params(&mut params, &state);
    assert!(params.muffle_cutoff_hz.is_finite());
    assert!(
        params
            .direct_gain
            .iter()
            .all(|g| g.is_finite() && *g >= 0.0)
    );

    assert_eq!(clamp_bounce_depth_pure(u8::MAX), MAX_BOUNCE_DEPTH);
    assert_eq!(
        validate_bounce_depth_pure(MAX_BOUNCE_DEPTH + 1),
        Err(AcousticBoundError::BounceDepthExceeded {
            depth: MAX_BOUNCE_DEPTH + 1,
            max_depth: MAX_BOUNCE_DEPTH,
        })
    );
    assert_eq!(clamp_absorption_bps_pure(u16::MAX), ABSORPTION_BPS_SCALE);
    assert_eq!(
        validate_absorption_bps_pure(ABSORPTION_BPS_SCALE + 1),
        Err(AcousticBoundError::AbsorptionOutOfRange {
            absorption_bps: ABSORPTION_BPS_SCALE + 1,
        })
    );
    let e0 = 10_000_u32;
    let e1 = reflect_energy_bps_pure(e0, 2_500);
    let e4 = attenuate_multi_bounce_energy_pure(e0, 2_500, 4);
    assert!(e4 <= e1 && e1 <= e0);
}
