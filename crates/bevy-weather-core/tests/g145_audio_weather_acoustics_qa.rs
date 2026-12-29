#![forbid(unsafe_code)]
//! G145.4 E2E QA suite for `bevy-weather-core`.
//!
//! Covers speed-of-sound (`343 m/s`) thunder delay clamping across zero,
//! negative, extreme finite, NaN, and Inf distances plus reduced-motion
//! lightning flash envelope gating.

use bevy_weather_core::{
    LightningMotionMode, MAX_THUNDER_DISTANCE_M, REDUCED_MOTION_MAX_FLASH_DELTA,
    REDUCED_MOTION_MAX_FLASH_LEVEL, SPEED_OF_SOUND_MPS, ThunderEvent,
    compute_thunder_delay_ms_clamped, evaluate_flash_envelope, thunder_delay_seconds,
};

#[test]
fn thunder_delay_clamps_extreme_finite_and_non_finite_distances() {
    assert!((thunder_delay_seconds(343.0) - 1.0).abs() < 1e-4);
    assert_eq!(thunder_delay_seconds(0.0), 0.0);
    assert_eq!(thunder_delay_seconds(-50.0), 0.0);
    assert_eq!(thunder_delay_seconds(f32::NAN), 0.0);
    assert_eq!(thunder_delay_seconds(f32::NEG_INFINITY), 0.0);
    assert!((thunder_delay_seconds(f32::INFINITY) - (50_000.0 / SPEED_OF_SOUND_MPS)).abs() < 1e-3);
    assert!((thunder_delay_seconds(100_000.0) - (50_000.0 / SPEED_OF_SOUND_MPS)).abs() < 1e-3);

    let far = ThunderEvent::from_strike_positions(1, [0.0, 0.0, 0.0], [1.0e20, 0.0, 0.0], 1.0);
    assert_eq!(far.distance_m, 50_000.0);
    assert!((far.delay_s - (50_000.0 / SPEED_OF_SOUND_MPS)).abs() < 1e-3);
    assert!(far.peak_intensity.is_finite() && (0.0..=1.0).contains(&far.peak_intensity));
    assert!(far.pan.is_finite() && (-1.0..=1.0).contains(&far.pan));

    let max_ms = compute_thunder_delay_ms_clamped(u64::MAX, 20);
    assert!(max_ms <= (MAX_THUNDER_DISTANCE_M * 1_000) / 300);
}

#[test]
fn reduced_motion_lightning_envelope_caps_intensity_and_delta() {
    let mut prev = 0.0_f32;
    for step in 0..80 {
        let age_s = step as f32 * 0.01;
        let sample = evaluate_flash_envelope(age_s, prev, LightningMotionMode::ReducedMotion, 1.0);
        assert!(sample.normalized_intensity.is_finite());
        assert!(sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1e-6);
        assert!(sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1e-6);
        prev = sample.normalized_intensity;
    }

    let nan_age = evaluate_flash_envelope(f32::NAN, 0.3, LightningMotionMode::ReducedMotion, 1.0);
    assert!(nan_age.normalized_intensity.is_finite());
    assert!(nan_age.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1e-6);
}
