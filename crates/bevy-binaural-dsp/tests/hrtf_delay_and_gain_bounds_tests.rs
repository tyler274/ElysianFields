use bevy_binaural_dsp::hrtf_delay_and_gain_bounds::{
    DEFAULT_HEAD_RADIUS_MM, HRTF_BOUNDS_KANI_HARNESS_COUNT, MAX_GAIN_BPS, Q15_MAX_MAG,
    StereoGainPairBps, acoustic_thunder_delay_ms_pure, clamp_itd_samples_pure,
    clamp_stereo_gains_bps_pure, max_itd_samples_pure, mix_limit_pair_q15_pure,
};

#[test]
fn itd_clamp_and_thunder_delay_match_physical_bounds() {
    assert_eq!(HRTF_BOUNDS_KANI_HARNESS_COUNT, 2);

    let cap_48k = max_itd_samples_pure(48_000, DEFAULT_HEAD_RADIUS_MM);
    assert!((30..=40).contains(&cap_48k));
    assert_eq!(
        clamp_itd_samples_pure(i32::MAX, 48_000, DEFAULT_HEAD_RADIUS_MM),
        cap_48k as i32
    );
    assert_eq!(
        clamp_itd_samples_pure(i32::MIN, 48_000, DEFAULT_HEAD_RADIUS_MM),
        -(cap_48k as i32)
    );
    assert_eq!(
        clamp_itd_samples_pure(12, 48_000, DEFAULT_HEAD_RADIUS_MM),
        12
    );

    assert_eq!(acoustic_thunder_delay_ms_pure(0), 0);
    assert_eq!(acoustic_thunder_delay_ms_pure(343), 1_000);
    assert_eq!(acoustic_thunder_delay_ms_pure(3_430), 10_000);
    assert!(acoustic_thunder_delay_ms_pure(u32::MAX) > acoustic_thunder_delay_ms_pure(3_430));
}

#[test]
fn ild_gain_clamp_and_peak_linked_limiter_preserve_balance_and_ceiling() {
    let clamped = clamp_stereo_gains_bps_pure(u16::MAX, 5_000);
    assert_eq!(clamped.left_bps, MAX_GAIN_BPS);
    assert_eq!(clamped.right_bps, 5_000);

    let (ol, or) = mix_limit_pair_q15_pure(i32::MAX, i32::MAX / 2, clamped, Q15_MAX_MAG);
    assert!((-Q15_MAX_MAG..=Q15_MAX_MAG).contains(&ol));
    assert!((-Q15_MAX_MAG..=Q15_MAX_MAG).contains(&or));
    assert!(ol > or);

    let (zl, zr) = mix_limit_pair_q15_pure(
        20_000,
        -20_000,
        StereoGainPairBps {
            left_bps: 10_000,
            right_bps: 10_000,
        },
        0,
    );
    assert_eq!((zl, zr), (0, 0));
}
