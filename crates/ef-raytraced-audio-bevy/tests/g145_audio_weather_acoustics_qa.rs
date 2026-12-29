#![forbid(unsafe_code)]
//! G145.4 E2E QA suite for `ef-raytraced-audio-bevy`.
//!
//! Covers exact `343 m/s` thunder delay, extreme-finite bolt horizon saturation
//! (no `f32` overflow collapse to `0.0 m`), non-finite elapsed fallback parity,
//! indoor/outdoor weather rain-muffling, and reduced-motion thunder cutoff.

use bevy_raytraced_audio::{AcousticBands, RoomAcoustics, SPEED_OF_SOUND_MPS};
use bevy_weather_core::WeatherParameters;
use ef_raytraced_audio_bevy::{
    PendingThunderQueue, compute_weather_audio_coupling, schedule_thunder_from_bolt_world_pos,
};

#[test]
fn extreme_finite_bolt_saturates_to_horizon_and_elapsed_fallback_stays_in_seconds() {
    let exact =
        schedule_thunder_from_bolt_world_pos([343.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.9, false);
    assert!((exact.distance_m - 343.0).abs() < 1e-3);
    assert!((exact.total_delay_s - 1.0).abs() < 1e-4);

    // Huge finite coordinates must saturate to 50 km, NOT overflow to +Inf and collapse to 0.0 m.
    let far = schedule_thunder_from_bolt_world_pos([1.0e20, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0, true);
    assert_eq!(far.distance_m, 50_000.0);
    assert!((far.total_delay_s - (50_000.0 / SPEED_OF_SOUND_MPS)).abs() < 1e-3);

    // Non-finite bolt position sanitizes cleanly to 0.0 m without NaN propagation.
    let bad =
        schedule_thunder_from_bolt_world_pos([f32::NAN, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0, false);
    assert_eq!(bad.distance_m, 0.0);
    assert_eq!(bad.total_delay_s, 0.0);

    // Poisoned `remaining_s = NaN` must fall back to `total_delay_s` (seconds), NOT `delay / 343`.
    let mut queue = PendingThunderQueue::new();
    let mut entry =
        schedule_thunder_from_bolt_world_pos([686.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.8, true);
    entry.remaining_s = f32::NAN;
    queue.enqueue(entry);
    let ready = queue.tick(0.016);
    assert_eq!(ready.len(), 1);
    assert!((ready[0].elapsed_s - 2.0).abs() < 1e-3);
    assert!(ready[0].spatial_params.muffle_cutoff_hz <= 1_250.0);
}

#[test]
fn weather_coupling_attenuates_rain_indoors_and_sanitizes_non_finite_inputs() {
    let storm = WeatherParameters {
        rain_intensity: 1.0,
        fog_density: 0.01,
        wind_vec: [12.0, 0.0, 5.0],
        ..WeatherParameters::default()
    };
    let outdoors = RoomAcoustics {
        room_volume_m3: 0.0,
        mean_free_path_m: 100.0,
        rt60_s: AcousticBands::uniform(0.05),
        avg_absorption: AcousticBands::uniform(1.0),
        outdoor_factor: 1.0,
        hit_fraction: 0.0,
    };
    let indoors = RoomAcoustics {
        room_volume_m3: 450.0,
        mean_free_path_m: 6.0,
        rt60_s: AcousticBands::uniform(1.4),
        avg_absorption: AcousticBands::uniform(0.25),
        outdoor_factor: 0.0,
        hit_fraction: 1.0,
    };

    let c_out = compute_weather_audio_coupling(&storm, &outdoors);
    let c_in = compute_weather_audio_coupling(&storm, &indoors);
    assert!(c_in.rain_muffle_cutoff_hz < c_out.rain_muffle_cutoff_hz);
    assert!(c_in.rain_gain < c_out.rain_gain);
    assert!(c_in.wind_gain < c_out.wind_gain);

    let poison = WeatherParameters {
        rain_intensity: f32::NAN,
        fog_density: f32::INFINITY,
        wind_vec: [f32::NAN, f32::NEG_INFINITY, 0.0],
        ..WeatherParameters::default()
    };
    let c_safe = compute_weather_audio_coupling(&poison, &indoors);
    assert!(c_safe.rain_muffle_cutoff_hz.is_finite());
    assert!(c_safe.rain_gain.is_finite() && (0.0..=1.0).contains(&c_safe.rain_gain));
    assert!(c_safe.wind_gain.is_finite() && (0.0..=1.0).contains(&c_safe.wind_gain));
}
