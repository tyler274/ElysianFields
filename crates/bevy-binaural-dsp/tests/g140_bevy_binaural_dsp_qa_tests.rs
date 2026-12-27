#![forbid(unsafe_code)]

//! Integration QA covering binaural HRTF ITD/ILD delay and attenuation bounds,
//! azimuth/elevation pan continuity, NaN/Inf input sanitization, and finite
//! bounded stereo PCM output.

use std::f32::consts::FRAC_PI_2;

use bevy_binaural_dsp::{
    BinauralSpatialProcessor, DEFAULT_HEAD_RADIUS_M, DEFAULT_HEAD_RADIUS_MM, DspError,
    ListeningMode, MAX_GAIN_BPS, MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ, Q15_MAX_MAG,
    SpatialDspParams, StereoGainPairBps, acoustic_thunder_delay_ms_pure, clamp_ceiling_q15_pure,
    clamp_itd_samples_pure, clamp_stereo_gains_bps_pure, constant_power_gains,
    max_itd_samples_pure, mix_limit_pair_q15_pure, normalize_direction, pinna_notch_freq_hz,
    sanitize_sample, soft_limit, woodworth_itd_pair, woodworth_itd_seconds,
};

#[test]
fn itd_ild_delay_and_limiter_bounds_hold_across_extremes() {
    let cap_48k = max_itd_samples_pure(48_000, DEFAULT_HEAD_RADIUS_MM) as i32;
    assert!(cap_48k > 0);
    assert_eq!(
        clamp_itd_samples_pure(i32::MIN, 48_000, DEFAULT_HEAD_RADIUS_MM),
        -cap_48k
    );
    assert_eq!(
        clamp_itd_samples_pure(i32::MAX, 48_000, DEFAULT_HEAD_RADIUS_MM),
        cap_48k
    );
    assert_eq!(acoustic_thunder_delay_ms_pure(0), 0);
    assert_eq!(acoustic_thunder_delay_ms_pure(343), 1_000);
    assert!(acoustic_thunder_delay_ms_pure(1_000) > acoustic_thunder_delay_ms_pure(343));

    let clamped_gains = clamp_stereo_gains_bps_pure(u16::MAX, 5_000);
    assert_eq!(
        clamped_gains,
        StereoGainPairBps {
            left_bps: MAX_GAIN_BPS,
            right_bps: 5_000,
        }
    );
    assert_eq!(clamp_ceiling_q15_pure(-100), 0);
    assert_eq!(clamp_ceiling_q15_pure(i32::MAX), Q15_MAX_MAG);

    let (ol, or) = mix_limit_pair_q15_pure(i32::MAX, i32::MIN, clamped_gains, 24_000);
    assert!((-24_000..=24_000).contains(&ol));
    assert!((-24_000..=24_000).contains(&or));
    assert_eq!(
        mix_limit_pair_q15_pure(10_000, -10_000, clamped_gains, 0),
        (0, 0)
    );

    // Woodworth ITD is symmetric between left and right and zero straight ahead.
    let (fl, fr) = woodworth_itd_pair([0.0, 0.0, -1.0], DEFAULT_HEAD_RADIUS_M);
    assert_eq!((fl, fr), (0.0, 0.0));
    let (rl, rr) = woodworth_itd_pair([1.0, 0.0, 0.0], DEFAULT_HEAD_RADIUS_M);
    let (ll, lr) = woodworth_itd_pair([-1.0, 0.0, 0.0], DEFAULT_HEAD_RADIUS_M);
    assert!(rl > 0.0 && rr == 0.0);
    assert!(ll == 0.0 && lr > 0.0);
    assert!((rl - lr).abs() <= 1.0e-6);
    assert!(woodworth_itd_seconds(f32::NAN, DEFAULT_HEAD_RADIUS_M) == 0.0);
}

#[test]
fn azimuth_elevation_pan_continuity_and_sample_sanitization_hold() {
    // Zero and non-finite directions fall back cleanly to straight ahead.
    assert_eq!(normalize_direction([0.0, 0.0, 0.0]), [0.0, 0.0, -1.0]);
    assert_eq!(
        normalize_direction([f32::NAN, f32::INFINITY, f32::NEG_INFINITY]),
        [0.0, 0.0, -1.0]
    );

    // Constant-power pan preserves unit energy across [-1, 1] and is continuous.
    let mut prev_l = 1.0_f32;
    let mut prev_r = 0.0_f32;
    for step in 0..=20 {
        let pan = -1.0 + (step as f32) * 0.1;
        let (gl, gr) = constant_power_gains(pan);
        let energy = gl * gl + gr * gr;
        assert!((energy - 1.0).abs() <= 1.0e-5);
        assert!((gl - prev_l).abs() <= 0.12);
        assert!((gr - prev_r).abs() <= 0.12);
        prev_l = gl;
        prev_r = gr;
    }

    // Pinna elevation notch sweeps monotonically from ~5.0 kHz to ~10.5 kHz.
    let low = pinna_notch_freq_hz(-FRAC_PI_2);
    let mid = pinna_notch_freq_hz(0.0);
    let high = pinna_notch_freq_hz(FRAC_PI_2);
    assert!(low < mid && mid < high);
    assert!((low - 5_000.0).abs() <= 1.0);
    assert!((high - 10_500.0).abs() <= 1.0);

    // Sample sanitizer and soft limiter reject NaN/Inf/subnormal and bound output.
    assert_eq!(sanitize_sample(f32::NAN), 0.0);
    assert_eq!(sanitize_sample(f32::INFINITY), 0.0);
    assert_eq!(sanitize_sample(f32::NEG_INFINITY), 0.0);
    assert_eq!(sanitize_sample(1.0e-30), 0.0);
    assert!(soft_limit(100.0) < 1.0 && soft_limit(100.0) > 0.99);
    assert!(soft_limit(-100.0) > -1.0 && soft_limit(-100.0) < -0.99);
    assert_eq!(soft_limit(f32::NAN), 0.0);
}

#[test]
fn processor_sanitizes_extreme_inputs_and_outputs_bounded_stereo_pcm() {
    assert_eq!(
        BinauralSpatialProcessor::new(MIN_SAMPLE_RATE_HZ - 1).unwrap_err(),
        DspError::UnsupportedSampleRate(MIN_SAMPLE_RATE_HZ - 1)
    );
    assert_eq!(
        BinauralSpatialProcessor::new(MAX_SAMPLE_RATE_HZ + 1).unwrap_err(),
        DspError::UnsupportedSampleRate(MAX_SAMPLE_RATE_HZ + 1)
    );

    let mut proc = BinauralSpatialProcessor::new(48_000).expect("48k processor");
    proc.set_listening_mode(ListeningMode::HeadphonesBinaural);
    proc.set_params_immediate(&SpatialDspParams {
        direction_local: [1.0, 0.1, -0.2],
        direct_gain: [1.5, 1.2, 1.0],
        muffle_cutoff_hz: f32::NAN,
        propagation_delay_s: 0.002,
        doppler_ratio: f32::INFINITY,
        early_taps: Vec::new(),
        rt60_s: [0.4, 0.35, 0.25],
        room_volume_m3: 200.0,
        outdoor_factor: 0.2,
    });

    let mut mono = vec![0.0_f32; 256];
    for (i, s) in mono.iter_mut().enumerate() {
        *s = match i {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => 25.0,
            4 => -25.0,
            _ => ((i as f32) * 0.15).sin() * 0.5,
        };
    }
    let mut stereo = vec![[0.0_f32; 2]; 256];
    proc.process_block(&mono, &mut stereo);

    for frame in &stereo {
        assert!(frame[0].is_finite() && frame[1].is_finite());
        assert!(frame[0].abs() < 1.0 && frame[1].abs() < 1.0);
    }
}
