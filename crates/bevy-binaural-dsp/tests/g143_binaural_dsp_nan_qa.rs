#![forbid(unsafe_code)]

//! G143 QA verifying binaural DSP HRTF/ITD/ILD NaN/Inf clamping, acoustic delay
//! monotonicity, sample-rate bounds, and peak-linked mix limiter safety.

use bevy_binaural_dsp::{
    BinauralSpatialProcessor, DEFAULT_HEAD_RADIUS_M, DspError, HrtfAngles, MAX_GAIN_BPS,
    MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ, Q15_MAX_MAG, acoustic_thunder_delay_ms_pure,
    clamp_ceiling_q15_pure, clamp_gain_bps_pure, clamp_itd_samples_pure,
    clamp_stereo_gains_bps_pure, constant_power_gains, max_itd_samples_pure,
    mix_limit_pair_q15_pure, normalize_direction, sanitize_sample, soft_limit, woodworth_itd_pair,
    woodworth_itd_seconds,
};

#[test]
fn hrtf_direction_itd_and_soft_limiter_sanitize_non_finite_inputs() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e-30] {
        assert_eq!(sanitize_sample(bad), 0.0);
        let limited = soft_limit(bad);
        assert!(limited.is_finite());
        assert!(limited.abs() < 1.0);
    }
    assert!(soft_limit(100.0) < 1.0 && soft_limit(100.0) > 0.85);
    assert!(soft_limit(-100.0) > -1.0 && soft_limit(-100.0) < -0.85);

    assert_eq!(
        normalize_direction([f32::NAN, f32::INFINITY, 0.0]),
        [0.0, 0.0, -1.0]
    );
    let angles = HrtfAngles::from_direction([f32::NEG_INFINITY, f32::NAN, 0.0]);
    assert!(angles.lateral_rad.is_finite());
    assert!(angles.elevation_rad.is_finite());
    assert!(angles.front_back.is_finite());
    assert!(angles.pan.is_finite());

    let itd_nan = woodworth_itd_seconds(f32::NAN, f32::NAN);
    assert_eq!(itd_nan, 0.0);
    let itd_neg = woodworth_itd_seconds(1.0, -0.5);
    assert!(itd_neg.is_finite() && itd_neg >= 0.0);

    let (dl, dr) = woodworth_itd_pair([f32::NAN, 0.0, 0.0], DEFAULT_HEAD_RADIUS_M);
    assert!(dl.is_finite() && dr.is_finite());
    assert_eq!((dl, dr), (0.0, 0.0));

    let (gl, gr) = constant_power_gains(f32::NAN);
    assert!(gl.is_finite() && gr.is_finite());
}

#[test]
fn integer_itd_ild_limiter_and_sample_rate_bounds_hold_at_extremes() {
    let cap = max_itd_samples_pure(48_000, 88) as i32;
    assert!(cap > 0);
    assert_eq!(clamp_itd_samples_pure(i32::MAX, 48_000, 88), cap);
    assert_eq!(clamp_itd_samples_pure(i32::MIN, 48_000, 88), -cap);

    assert_eq!(acoustic_thunder_delay_ms_pure(0), 0);
    assert_eq!(acoustic_thunder_delay_ms_pure(343), 1_000);
    assert!(acoustic_thunder_delay_ms_pure(u32::MAX) > acoustic_thunder_delay_ms_pure(1_000));

    assert_eq!(clamp_gain_bps_pure(u16::MAX), MAX_GAIN_BPS);
    let gains = clamp_stereo_gains_bps_pure(u16::MAX, 20_000);
    assert_eq!(
        (gains.left_bps, gains.right_bps),
        (MAX_GAIN_BPS, MAX_GAIN_BPS)
    );

    assert_eq!(clamp_ceiling_q15_pure(-500), 0);
    assert_eq!(clamp_ceiling_q15_pure(i32::MAX), Q15_MAX_MAG);
    assert_eq!(mix_limit_pair_q15_pure(30_000, -30_000, gains, 0), (0, 0));
    let (ol, or) = mix_limit_pair_q15_pure(i32::MAX, i32::MIN, gains, Q15_MAX_MAG);
    assert!((-Q15_MAX_MAG..=Q15_MAX_MAG).contains(&ol));
    assert!((-Q15_MAX_MAG..=Q15_MAX_MAG).contains(&or));

    assert_eq!(
        BinauralSpatialProcessor::new(MIN_SAMPLE_RATE_HZ - 1).err(),
        Some(DspError::UnsupportedSampleRate(MIN_SAMPLE_RATE_HZ - 1))
    );
    assert_eq!(
        BinauralSpatialProcessor::new(MAX_SAMPLE_RATE_HZ + 1).err(),
        Some(DspError::UnsupportedSampleRate(MAX_SAMPLE_RATE_HZ + 1))
    );
}
