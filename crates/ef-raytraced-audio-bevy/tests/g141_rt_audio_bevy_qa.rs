//! G141.56 QA integration tests for `ef-raytraced-audio-bevy`.
//!
//! Covers ray-bounce depth and absorption basis-point bounds, monotonic reflection
//! energy attenuation, non-finite direction sanitization, `AcousticPulseBuffer`
//! capacity/decay bounds, and deterministic `PendingThunderQueue` scheduling.

#![forbid(unsafe_code)]

use bevy_raytraced_audio::{AcousticSurfaceHit, SPEED_OF_SOUND_MPS, Vec3};
use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, AcousticPulseBuffer, MAX_BOUNCE_DEPTH,
    PendingThunderQueue, attenuate_multi_bounce_energy_pure, clamp_absorption_bps_pure,
    clamp_bounce_depth_pure, direction_to_bearing_elevation, normalize_arc_position,
    raytracer_dir_to_binaural_dir, reflect_energy_bps_pure, validate_absorption_bps_pure,
    validate_bounce_depth_pure,
};

#[test]
fn ray_bounce_absorption_bounds_and_monotonic_energy_attenuation_hold() {
    assert_eq!(clamp_bounce_depth_pure(u8::MAX), MAX_BOUNCE_DEPTH);
    assert_eq!(
        validate_bounce_depth_pure(MAX_BOUNCE_DEPTH),
        Ok(MAX_BOUNCE_DEPTH)
    );
    assert_eq!(
        validate_bounce_depth_pure(MAX_BOUNCE_DEPTH + 1),
        Err(AcousticBoundError::BounceDepthExceeded {
            depth: MAX_BOUNCE_DEPTH + 1,
            max_depth: MAX_BOUNCE_DEPTH,
        })
    );

    assert_eq!(clamp_absorption_bps_pure(u16::MAX), ABSORPTION_BPS_SCALE);
    assert_eq!(
        validate_absorption_bps_pure(ABSORPTION_BPS_SCALE),
        Ok(ABSORPTION_BPS_SCALE)
    );
    assert_eq!(
        validate_absorption_bps_pure(ABSORPTION_BPS_SCALE + 1),
        Err(AcousticBoundError::AbsorptionOutOfRange {
            absorption_bps: ABSORPTION_BPS_SCALE + 1,
        })
    );

    // Zero absorption preserves energy; full absorption zeros it; partial decreases monotonically.
    assert_eq!(reflect_energy_bps_pure(u32::MAX, 0), u32::MAX);
    assert_eq!(reflect_energy_bps_pure(u32::MAX, ABSORPTION_BPS_SCALE), 0);

    let e0 = 10_000u32;
    let e1 = attenuate_multi_bounce_energy_pure(e0, 2_500, 1);
    let e2 = attenuate_multi_bounce_energy_pure(e0, 2_500, 2);
    let e_cap = attenuate_multi_bounce_energy_pure(e0, 2_500, u8::MAX);
    assert_eq!(e1, 7_500);
    assert_eq!(e2, 5_625);
    assert!(e_cap <= e2);
    assert_eq!(
        e_cap,
        attenuate_multi_bounce_energy_pure(e0, 2_500, MAX_BOUNCE_DEPTH)
    );
}

#[test]
fn direction_conversion_and_compass_helpers_sanitize_non_finite_vectors() {
    // Raytracer +Z forward maps to binaural -Z forward.
    let forward = raytracer_dir_to_binaural_dir(Vec3::new(0.0, 0.0, 1.0));
    assert!((forward[0]).abs() < 1.0e-5);
    assert!((forward[1]).abs() < 1.0e-5);
    assert!((forward[2] + 1.0).abs() < 1.0e-5);

    // Non-finite or degenerate vectors fall back to unit forward [0, 0, -1].
    for bad in [
        Vec3::new(f32::NAN, 0.0, 1.0),
        Vec3::new(f32::INFINITY, f32::NEG_INFINITY, 0.0),
        Vec3::new(0.0, 0.0, 0.0),
    ] {
        let out = raytracer_dir_to_binaural_dir(bad);
        assert_eq!(out, [0.0, 0.0, -1.0]);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    let (bearing, elev) = direction_to_bearing_elevation([f32::NAN, 0.0, -1.0]);
    assert!(bearing.is_finite() && elev.is_finite());
    let arc_nan = normalize_arc_position(f32::NAN);
    assert!(arc_nan.is_finite() && (-1.0..=1.0).contains(&arc_nan));
}

#[test]
fn acoustic_pulse_buffer_enforces_capacity_clamping_and_deterministic_decay() {
    let mut buf = AcousticPulseBuffer::new(2, f32::NAN, -1.0);
    assert!(buf.default_lifetime_s.is_finite() && buf.default_lifetime_s > 0.0);
    assert_eq!(buf.min_intensity, 0.0);

    for (id, intensity) in [(1u64, 0.3_f32), (2, 1.5_f32), (3, 0.8_f32)] {
        buf.push_hit(
            AcousticSurfaceHit {
                position: Vec3::new(0.0, 1.0, 0.0),
                normal: Vec3::new(0.0, 0.0, 1.0),
                intensity,
                band_color_hint: [f32::NAN, 2.0, -0.5],
                source_id: id,
            },
            false,
        );
    }
    assert_eq!(buf.len(), 2);
    assert_eq!(buf.pulses[0].hit.source_id, 2);
    assert!((buf.pulses[0].remaining_intensity - 1.0).abs() < 1.0e-6);
    assert_eq!(buf.pulses[1].hit.source_id, 3);
    assert!(
        buf.pulses[0]
            .hit
            .band_color_hint
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );

    // Negative or NaN dt is sanitized to 0.0; large dt expires all pulses.
    buf.decay(f32::NAN);
    buf.decay(-5.0);
    assert_eq!(buf.len(), 2);
    buf.decay(buf.default_lifetime_s + 0.1);
    assert!(buf.is_empty());
}

#[test]
fn pending_thunder_queue_schedules_speed_of_sound_delay_deterministically() {
    let mut qa = PendingThunderQueue::new();
    let mut qb = PendingThunderQueue::new();
    let bolt = [0.0, 0.0, -SPEED_OF_SOUND_MPS];
    let listener = [0.0, 0.0, 0.0];

    let ea = qa.schedule_thunder_from_bolt_world_pos(bolt, listener, 0.9, true);
    let eb = qb.schedule_thunder_from_bolt_world_pos(bolt, listener, 0.9, true);
    assert_eq!(ea, eb);
    assert_eq!(qa.visual_flashes_triggered, 1);
    assert_eq!(qa.last_flash_strike_id, Some(ea.strike_id));
    assert!((ea.distance_m - SPEED_OF_SOUND_MPS).abs() < 1.0e-3);
    assert!((ea.total_delay_s - 1.0).abs() < 1.0e-3);
    assert!(ea.visual_flash_triggered);
    assert!(ea.reduced_motion);
    assert_eq!(qa.entries, qb.entries);
    assert_eq!(qa.visual_flashes_triggered, qb.visual_flashes_triggered);
    assert_eq!(qa.last_flash_strike_id, qb.last_flash_strike_id);
    assert_eq!(qa.cracks_fired, qb.cracks_fired);
}
