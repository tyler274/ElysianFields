#![forbid(unsafe_code)]

use bevy_raytraced_audio::{AcousticSurfaceHit, Vec3 as AcousticVec3};
use bevy_weather_core::{LightningBoltGeometry, LightningSegment};
use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, AcousticPulseBuffer, HudCompassArc, MAX_BOUNCE_DEPTH,
    PendingThunderQueue, SPEED_OF_SOUND_MPS, attenuate_multi_bounce_energy_pure,
    clamp_absorption_bps_pure, clamp_bounce_depth_pure, direction_to_bearing_elevation,
    nearest_point_on_bolt, nearest_point_on_segment, normalize_arc_position,
    raytracer_dir_to_binaural_dir, reflect_energy_bps_pure, schedule_thunder_from_bolt_oriented,
    schedule_thunder_from_bolt_world_pos, validate_absorption_bps_pure, validate_bounce_depth_pure,
};

fn assert_vec3_finite(v: [f32; 3]) {
    assert!(v.iter().all(|c| c.is_finite()), "non-finite vec3: {v:?}");
}

#[test]
fn thunder_delay_matches_343_mps_and_extreme_coords_stay_finite() {
    let entry =
        schedule_thunder_from_bolt_world_pos([0.0, 0.0, -343.0], [0.0, 0.0, 0.0], 0.9, false);
    assert!(entry.visual_flash_triggered);
    assert!((entry.distance_m - 343.0).abs() < 1.0e-3);
    assert!((entry.total_delay_s - 1.0).abs() < 1.0e-3);
    assert!((entry.remaining_s - entry.total_delay_s).abs() < 1.0e-6);

    let mut queue = PendingThunderQueue::new();
    queue.enqueue(entry);
    assert!(queue.tick(0.5).is_empty());
    let ready = queue.tick(0.5);
    assert_eq!(ready.len(), 1);
    assert!(ready[0].scheduled_delay_s.is_finite());
    assert!(ready[0].elapsed_s.is_finite());

    for coord in [
        1.0e25_f32,
        f32::MAX,
        f32::MIN,
        f32::NAN,
        f32::INFINITY,
        -f32::INFINITY,
    ] {
        let extreme = schedule_thunder_from_bolt_oriented(
            99,
            [coord, -coord, coord],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            coord,
            true,
        );
        assert!(extreme.distance_m.is_finite());
        assert!(extreme.distance_m >= 0.0 && extreme.distance_m <= 50_000.0);
        assert!(extreme.total_delay_s.is_finite());
        assert!(extreme.intensity.is_finite() && (0.0..=1.0).contains(&extreme.intensity));
        assert!(extreme.pan.is_finite() && (-1.0..=1.0).contains(&extreme.pan));
        assert_vec3_finite(extreme.direction_local_dsp);
    }
    assert!((SPEED_OF_SOUND_MPS - 343.0).abs() < 1.0e-3);
}

#[test]
fn nearest_point_on_segment_and_bolt_handle_extreme_finite_inputs() {
    let mid = nearest_point_on_segment([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [4.0, 3.0, 0.0]);
    assert!((mid[0] - 4.0).abs() < 1.0e-4);
    assert!(mid[1].abs() < 1.0e-4);

    // Regression guard: 1e25 and f32::MAX segments previously overflowed f32 len_sq to Inf -> NaN.
    for scale in [1.0e25_f32, f32::MAX * 0.5, f32::MAX] {
        let p = nearest_point_on_segment([0.0, 0.0, 0.0], [scale, 0.0, 0.0], [scale, 0.0, 0.0]);
        assert_vec3_finite(p);
    }

    let degen = nearest_point_on_segment([f32::NAN, 1.0, 2.0], [f32::INFINITY, 1.0, 2.0], [0.0; 3]);
    assert_vec3_finite(degen);

    let bolt = LightningBoltGeometry {
        seed: 1,
        origin: [0.0, 0.0, 0.0],
        target: [1.0e25, 0.0, 0.0],
        segments: vec![LightningSegment {
            start: [0.0, 0.0, 0.0],
            end: [1.0e25, 0.0, 0.0],
            generation: 0,
            thickness: 1.0,
        }],
    };
    let nearest = nearest_point_on_bolt(&bolt, AcousticVec3::new(0.0, 10.0, 0.0));
    assert!(nearest.is_some());
    assert_vec3_finite(nearest.expect("nearest point").to_array());
}

#[test]
fn raytracer_dir_and_compass_arc_clamp_extreme_inputs() {
    let fwd = raytracer_dir_to_binaural_dir(AcousticVec3::new(0.0, 0.0, 1.0));
    assert!((fwd[2] + 1.0).abs() < 1.0e-5);

    for bad in [
        AcousticVec3::new(0.0, 0.0, 0.0),
        AcousticVec3::new(1.0e25, 0.0, 0.0),
        AcousticVec3::new(f32::MAX, f32::MAX, f32::MAX),
        AcousticVec3::new(f32::NAN, f32::INFINITY, -f32::INFINITY),
    ] {
        let out = raytracer_dir_to_binaural_dir(bad);
        assert_vec3_finite(out);
        let norm = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
        assert!((norm - 1.0).abs() < 1.0e-4);

        let (bearing, elev) = direction_to_bearing_elevation(bad.to_array());
        assert!(
            bearing.is_finite()
                && (-std::f32::consts::PI..=std::f32::consts::PI).contains(&bearing)
        );
        assert!(
            elev.is_finite()
                && (-std::f32::consts::FRAC_PI_2..=std::f32::consts::FRAC_PI_2).contains(&elev)
        );
        let arc_x = normalize_arc_position(bearing);
        assert!(arc_x.is_finite() && (-1.0..=1.0).contains(&arc_x));
    }
    assert_eq!(normalize_arc_position(f32::NAN), 0.0);
    assert_eq!(normalize_arc_position(f32::INFINITY), 0.0);

    let mut pulses = AcousticPulseBuffer::new(4, f32::NAN, f32::INFINITY);
    pulses.push_hit(
        AcousticSurfaceHit {
            position: AcousticVec3::ZERO,
            normal: AcousticVec3::new(0.0, 1.0, 0.0),
            intensity: 0.8,
            band_color_hint: [f32::NAN, 2.0, -1.0],
            source_id: 7,
        },
        true,
    );
    assert_eq!(pulses.len(), 1);
    pulses.decay(f32::NAN);
    assert_eq!(pulses.len(), 1);
    pulses.decay(f32::INFINITY);
    assert_eq!(pulses.len(), 1);

    let mut arc = HudCompassArc::new(4, f32::NAN);
    arc.push_transient(1, [f32::MAX, 0.0, 0.0], 2.5, false, [f32::NAN; 3], true);
    arc.refresh(0.1, Vec::new());
    assert_eq!(arc.indicators().len(), 1);
    assert!(arc.indicators()[0].arc_x.is_finite());
    assert!((0.0..=1.0).contains(&arc.indicators()[0].intensity));
}

#[test]
fn bounce_depth_and_absorption_energy_stay_monotonic() {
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

    let e0 = u32::MAX;
    let e1 = reflect_energy_bps_pure(e0, 2_500);
    let e2 = attenuate_multi_bounce_energy_pure(e0, 2_500, u8::MAX);
    assert!(e1 <= e0);
    assert!(e2 <= e1);
    assert_eq!(reflect_energy_bps_pure(e0, u16::MAX), 0);
    assert_eq!(reflect_energy_bps_pure(e0, 0), e0);
}
