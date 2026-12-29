//! Regression tests for the `ef-raytraced-audio-bevy` hardening audit.

#![forbid(unsafe_code)]

use bevy_binaural_dsp::SpatialDspParams;
use bevy_raytraced_audio::{AcousticBands, AcousticSurfaceHit, RoomAcoustics, Vec3};
use bevy_weather_core::WeatherParameters;
use ef_raytraced_audio_bevy::thunder::MAX_PENDING_THUNDER_ENTRIES;
use ef_raytraced_audio_bevy::{
    AcousticPulseBuffer, HudCompassArc, PendingThunderQueue, apply_weather_coupling_to_params,
    compute_weather_audio_coupling,
};

#[test]
fn pending_thunder_queue_caps_entries_and_evicts_nan_remaining() {
    let mut queue = PendingThunderQueue::new();
    for i in 0..(MAX_PENDING_THUNDER_ENTRIES + 20) {
        let dist = 343.0 + i as f32;
        let _ = queue.schedule_thunder_from_bolt_world_pos(
            [0.0, 0.0, -dist],
            [0.0, 0.0, 0.0],
            0.9,
            false,
        );
    }
    assert_eq!(queue.len(), MAX_PENDING_THUNDER_ENTRIES);

    // Inject a corrupted NaN countdown and ensure tick() evicts it cleanly.
    queue.entries[0].remaining_s = f32::NAN;
    let ready = queue.tick(0.016);
    assert_eq!(ready.len(), 1);
    assert!(ready[0].elapsed_s.is_finite());
    assert_eq!(queue.len(), MAX_PENDING_THUNDER_ENTRIES - 1);
}

#[test]
fn accessibility_buffers_cap_transients_evict_nan_and_sanitize_colors() {
    let mut compass = HudCompassArc::new(4, 1.5);
    for i in 0..12 {
        compass.push_transient(
            i,
            [1.0, 0.0, -1.0],
            0.5 + (i as f32) * 0.03,
            false,
            [f32::NAN, -2.0, 9.0],
            true,
        );
    }
    assert_eq!(compass.transient_markers.len(), 4);
    for m in &compass.transient_markers {
        assert_eq!(m.band_color_hint, [0.0, 0.0, 1.0]);
    }
    compass.transient_markers[0].age_s = f32::NAN;
    compass.refresh(0.016, Vec::new());
    assert_eq!(compass.transient_markers.len(), 3);

    let mut pulse_buf = AcousticPulseBuffer::new(4, 1.5, 0.02);
    pulse_buf.push_hit(
        AcousticSurfaceHit {
            position: Vec3::ZERO,
            normal: Vec3::UP,
            intensity: 0.8,
            band_color_hint: [f32::INFINITY, -0.5, 0.4],
            source_id: 7,
        },
        false,
    );
    assert_eq!(pulse_buf.pulses[0].hit.band_color_hint, [0.0, 0.0, 0.4]);
    pulse_buf.pulses[0].age_s = f32::NAN;
    pulse_buf.decay(0.016);
    assert!(pulse_buf.is_empty());
}

#[test]
fn weather_coupling_sanitizes_non_finite_rt60_gain_and_cutoff() {
    let weather = WeatherParameters {
        rain_intensity: 0.8,
        fog_density: f32::NAN,
        wind_vec: [f32::INFINITY, 0.0, -f32::NAN],
        ..WeatherParameters::default()
    };
    let room = RoomAcoustics {
        room_volume_m3: f32::NAN,
        mean_free_path_m: 1.0,
        rt60_s: AcousticBands {
            low: f32::NAN,
            mid: -1.0,
            high: f32::INFINITY,
        },
        avg_absorption: AcousticBands::ONE,
        outdoor_factor: 0.5,
        hit_fraction: 0.5,
    };
    let coupling = compute_weather_audio_coupling(&weather, &room);
    assert_eq!(coupling.reverb_rt60_s, [0.0, 0.0, 0.0]);
    assert_eq!(coupling.room_volume_m3, 0.0);
    assert!(coupling.rain_muffle_cutoff_hz.is_finite());

    let mut params = SpatialDspParams {
        direction_local: [0.0, 0.0, -1.0],
        direct_gain: [f32::NAN, 1.0, f32::INFINITY],
        muffle_cutoff_hz: f32::NAN,
        propagation_delay_s: 0.0,
        doppler_ratio: 1.0,
        early_taps: Vec::new(),
        rt60_s: [0.0; 3],
        room_volume_m3: 0.0,
        outdoor_factor: 0.0,
    };
    apply_weather_coupling_to_params(&mut params, &coupling);
    assert!(params.muffle_cutoff_hz.is_finite());
    assert!(params.direct_gain.iter().all(|g| g.is_finite()));
    assert!(params.rt60_s.iter().all(|r| r.is_finite() && *r >= 0.0));
}
