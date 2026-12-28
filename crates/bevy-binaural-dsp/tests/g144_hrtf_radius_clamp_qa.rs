#![forbid(unsafe_code)]

use std::f32::consts::FRAC_PI_2;

use bevy_binaural_dsp::{
    DEFAULT_HEAD_RADIUS_M, MAX_HEAD_RADIUS_MM, SPEED_OF_SOUND_M_S, woodworth_itd_pair,
    woodworth_itd_seconds,
};

#[test]
fn g144_woodworth_itd_upper_clamps_huge_finite_head_radius() {
    let max_radius_m = (MAX_HEAD_RADIUS_MM as f32) * 0.001;
    let expected_cap = (max_radius_m / SPEED_OF_SOUND_M_S) * (FRAC_PI_2 + FRAC_PI_2.sin());

    // Normal human head radius remains strictly unchanged.
    let human = woodworth_itd_seconds(FRAC_PI_2, DEFAULT_HEAD_RADIUS_M);
    let expected_human =
        (DEFAULT_HEAD_RADIUS_M / SPEED_OF_SOUND_M_S) * (FRAC_PI_2 + FRAC_PI_2.sin());
    assert!((human - expected_human).abs() < 1.0e-7);

    // Extreme finite radii must clamp to MAX_HEAD_RADIUS_MM (0.15 m) and stay inside 2 ms.
    for huge in [10.0_f32, 1.0e6_f32, f32::MAX] {
        let dt = woodworth_itd_seconds(FRAC_PI_2, huge);
        assert!(dt.is_finite());
        assert!((dt - expected_cap).abs() < 1.0e-7);
        assert!(dt <= 0.002);

        let (left_s, right_s) = woodworth_itd_pair([1.0, 0.0, 0.0], huge);
        assert!((left_s - expected_cap).abs() < 1.0e-7);
        assert_eq!(right_s, 0.0);
    }

    // Non-finite and non-positive radii continue falling back to DEFAULT_HEAD_RADIUS_M.
    for invalid in [
        0.0_f32,
        -0.5_f32,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        let dt = woodworth_itd_seconds(FRAC_PI_2, invalid);
        assert!((dt - expected_human).abs() < 1.0e-7);
    }
}
