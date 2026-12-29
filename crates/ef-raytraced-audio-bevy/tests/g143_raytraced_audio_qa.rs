//! G143.24 QA suite for `ef-raytraced-audio-bevy`:
//! - Thunder queue speed-of-sound (`343.0 m/s`) delay timing, NaN/Inf dt safety, and cap bounds
//! - Weather rain-muffling indoor/outdoor coupling and non-finite weather sanitization
//! - Ray-bounce depth and absorption basis-point monotonic attenuation bounds
//! - `raytracer_dir_to_binaural_dir` coordinate polarity bridge & NaN resilience

#![forbid(unsafe_code)]

use bevy_raytraced_audio::{AcousticBands, RoomAcoustics, Vec3 as AcousticVec3};
use bevy_weather_core::WeatherParameters;
use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, MAX_BOUNCE_DEPTH, PendingThunderQueue,
    SpatialDspParams, apply_weather_coupling_to_params, attenuate_multi_bounce_energy_pure,
    clamp_absorption_bps_pure, clamp_bounce_depth_pure, compute_weather_audio_coupling,
    raytracer_dir_to_binaural_dir, reflect_energy_bps_pure, schedule_thunder_from_bolt_world_pos,
    thunder::MAX_PENDING_THUNDER_ENTRIES, validate_absorption_bps_pure, validate_bounce_depth_pure,
};

#[test]
fn thunder_queue_honors_343_mps_ignores_non_finite_dt_and_caps_entries() {
    let mut queue = PendingThunderQueue::new();
    let entry_343 =
        queue.schedule_thunder_from_bolt_world_pos([0.0, 0.0, -343.0], [0.0; 3], 0.8, false);
    assert!(entry_343.visual_flash_triggered);
    assert!((entry_343.distance_m - 343.0).abs() < 1e-3);
    assert!((entry_343.total_delay_s - 1.0).abs() < 1e-3);

    // Non-finite or negative dt must never prematurely fire the thunder crack.
    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5, 0.0] {
        assert!(queue.tick(bad_dt).is_empty());
    }
    assert!(queue.tick(0.5).is_empty());
    let fired = queue.tick(0.51);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].strike_id, entry_343.strike_id);

    // Queue respects MAX_PENDING_THUNDER_ENTRIES cap without unbounded growth.
    for idx in 0..(MAX_PENDING_THUNDER_ENTRIES + 10) {
        let e = schedule_thunder_from_bolt_world_pos(
            [0.0, 0.0, -(343.0 + idx as f32)],
            [0.0; 3],
            0.7,
            true,
        );
        queue.enqueue(e);
    }
    assert_eq!(queue.len(), MAX_PENDING_THUNDER_ENTRIES);
}

#[test]
fn weather_coupling_muffles_indoors_and_sanitizes_non_finite_inputs() {
    let weather = WeatherParameters {
        rain_intensity: 0.9,
        fog_density: 0.01,
        wind_vec: [10.0, 0.0, 0.0],
        ..WeatherParameters::default()
    };
    let outdoor_room = RoomAcoustics {
        room_volume_m3: 0.0,
        mean_free_path_m: 100.0,
        rt60_s: AcousticBands::uniform(0.1),
        avg_absorption: AcousticBands::uniform(0.95),
        outdoor_factor: 0.9,
        hit_fraction: 0.1,
    };
    let indoor_room = RoomAcoustics {
        room_volume_m3: 120.0,
        mean_free_path_m: 4.5,
        rt60_s: AcousticBands::uniform(1.2),
        avg_absorption: AcousticBands::uniform(0.25),
        outdoor_factor: 0.0,
        hit_fraction: 1.0,
    };

    let out_c = compute_weather_audio_coupling(&weather, &outdoor_room);
    let in_c = compute_weather_audio_coupling(&weather, &indoor_room);
    assert!(out_c.rain_muffle_cutoff_hz > in_c.rain_muffle_cutoff_hz);
    assert!(out_c.rain_gain > in_c.rain_gain);
    assert!(in_c.rain_gain > 0.0);

    let bad_weather = WeatherParameters {
        rain_intensity: f32::NAN,
        fog_density: f32::INFINITY,
        wind_vec: [f32::NAN, f32::NEG_INFINITY, 0.0],
        ..WeatherParameters::default()
    };
    let bad_c = compute_weather_audio_coupling(&bad_weather, &indoor_room);
    assert!(bad_c.rain_muffle_cutoff_hz.is_finite());
    assert!(bad_c.rain_gain.is_finite());
    assert!(bad_c.wind_gain.is_finite());

    let mut params = SpatialDspParams {
        muffle_cutoff_hz: f32::NAN,
        ..SpatialDspParams::default()
    };
    apply_weather_coupling_to_params(&mut params, &in_c);
    assert!(params.muffle_cutoff_hz.is_finite());
    assert!(params.muffle_cutoff_hz <= in_c.rain_muffle_cutoff_hz + 1e-3);
}

#[test]
fn ray_bounce_absorption_and_dir_polarity_bridge_preserve_invariants() {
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

    let one = reflect_energy_bps_pure(10_000, 2_500);
    assert_eq!(one, 7_500);
    let multi = attenuate_multi_bounce_energy_pure(10_000, 2_500, 4);
    assert!(multi <= one);
    assert_eq!(reflect_energy_bps_pure(10_000, ABSORPTION_BPS_SCALE), 0);

    // Coordinate polarity flip: raytracer +Z forward maps to binaural -Z forward.
    assert_eq!(
        raytracer_dir_to_binaural_dir(AcousticVec3::new(0.0, 0.0, 1.0)),
        [0.0, 0.0, -1.0]
    );
    assert_eq!(
        raytracer_dir_to_binaural_dir(AcousticVec3::new(f32::NAN, 0.0, 0.0)),
        [0.0, 0.0, -1.0]
    );
}
