//! E2E audit tests for `bevy-raytraced-audio`: finite/clamped distance attenuation,
//! zero-distance handling, `343 m/s` propagation delay, and Doppler sanity checks.

#![forbid(unsafe_code)]

use bevy_raytraced_audio::{
    SPEED_OF_SOUND_MPS, Vec3, compute_air_absorption, compute_distance_gain, compute_doppler_ratio,
    compute_propagation_delay_s,
};

#[test]
fn distance_gain_and_propagation_delay_handle_nan_inf_and_zero() {
    assert!((SPEED_OF_SOUND_MPS - 343.0).abs() < 1e-4);

    // Zero distance & negative/NaN/Inf distances stay finite and bounded.
    assert_eq!(compute_distance_gain(0.0, 1.0), 1.0);
    assert_eq!(compute_distance_gain(0.0, 0.0), 1.0);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -10.0] {
        let g = compute_distance_gain(bad, 1.0);
        assert!(
            g.is_finite() && (0.0..=1.0).contains(&g),
            "bad gain={g} for {bad}"
        );

        let d = compute_propagation_delay_s(bad);
        assert!(d.is_finite() && d >= 0.0, "bad delay={d} for {bad}");

        let air = compute_air_absorption(bad);
        assert!(air.low.is_finite() && air.mid.is_finite() && air.high.is_finite());
    }

    // 343 m/s exact thunder crack timing.
    assert_eq!(compute_propagation_delay_s(0.0), 0.0);
    assert!((compute_propagation_delay_s(343.0) - 1.0).abs() < 1e-5);
    assert!((compute_propagation_delay_s(1_029.0) - 3.0).abs() < 1e-4);

    // Monotonic distance falloff.
    assert!(compute_distance_gain(10.0, 1.0) > compute_distance_gain(50.0, 1.0));
}

#[test]
fn doppler_ratio_handles_coincident_and_non_finite_poses() {
    let origin = Vec3::new(0.0, 0.0, 0.0);
    let vel = Vec3::new(20.0, 0.0, 0.0);
    assert_eq!(compute_doppler_ratio(origin, vel, origin, origin), 1.0);

    let nan_pos = Vec3::new(f32::NAN, 1.0, 0.0);
    let ratio = compute_doppler_ratio(nan_pos, vel, origin, origin);
    assert!(ratio.is_finite() && ratio > 0.0);
}
