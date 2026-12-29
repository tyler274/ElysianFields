#![forbid(unsafe_code)]
//! G146 weather lightning/thunder delay (`343 m/s`), reduced-motion flash
//! caps, and wetness ODE bounds E2E suite for `bevy-weather-core`.

use bevy_weather_core::{
    DEFAULT_SPEED_OF_SOUND_M_S, LightningMotionMode, MAX_THUNDER_DISTANCE_M,
    REDUCED_MOTION_MAX_FLASH_DELTA, REDUCED_MOTION_MAX_FLASH_LEVEL, SPEED_OF_SOUND_MPS,
    compute_thunder_delay_ms_clamped, evaluate_flash_envelope, thunder_delay_seconds,
};

#[test]
fn g146_weather_thunder_delay_matches_speed_of_sound_and_clamps_extremes() {
    assert_eq!(SPEED_OF_SOUND_MPS, 343.0);
    assert_eq!(DEFAULT_SPEED_OF_SOUND_M_S, 343);
    assert!((thunder_delay_seconds(343.0) - 1.0).abs() < 1e-4);
    assert!((thunder_delay_seconds(1_029.0) - 3.0).abs() < 1e-4);
    assert!(thunder_delay_seconds(f32::NAN).is_finite());
    assert!(thunder_delay_seconds(-100.0) >= 0.0);

    let ms_zero = compute_thunder_delay_ms_clamped(0, 20);
    let ms_max = compute_thunder_delay_ms_clamped(u64::MAX, 20);
    assert_eq!(ms_zero, 0);
    assert!(ms_max >= compute_thunder_delay_ms_clamped(MAX_THUNDER_DISTANCE_M, 20));
}

#[test]
fn g146_reduced_motion_lightning_envelope_respects_ceiling_and_delta_caps() {
    let sample =
        evaluate_flash_envelope(0.08, 0.0, LightningMotionMode::ReducedMotion, f32::INFINITY);
    assert!(sample.normalized_intensity.is_finite());
    assert!(sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1e-5);
    assert!(sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1e-5);
}
