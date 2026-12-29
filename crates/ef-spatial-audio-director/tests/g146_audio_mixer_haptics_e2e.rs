#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-spatial-audio-director`:
//! Woodworth ITD symmetry & clamping, 343 m/s thunder delay bounds, attenuation
//! monotonicity under NaN/Inf, VBAP energy bounds, and peak limiting.

use std::f32::consts::FRAC_PI_2;

use ef_spatial_audio_director::{
    AttenuationModel, MAX_ITD_SECONDS, MAX_LIGHTNING_DISTANCE_M, compute_itd_seconds,
    compute_vbap_51_gains, peak_limit, thunder_delay_ms_checked, thunder_delay_ms_clamped,
};

#[test]
fn woodworth_itd_and_vbap_resist_nan_inf_and_preserve_symmetry() {
    assert_eq!(compute_itd_seconds(f32::NAN), 0.0);
    assert_eq!(compute_itd_seconds(f32::INFINITY), 0.0);
    assert_eq!(compute_itd_seconds(f32::NEG_INFINITY), 0.0);

    let left = compute_itd_seconds(-FRAC_PI_2);
    let right = compute_itd_seconds(FRAC_PI_2);
    assert!((left + right).abs() <= 1.0e-6);
    assert!(left < 0.0 && right > 0.0);
    assert!(left.abs() <= MAX_ITD_SECONDS);
    assert!(right.abs() <= MAX_ITD_SECONDS);

    for az in [f32::NAN, f32::INFINITY, -3.0, -1.0, 0.0, 1.0, 3.0] {
        let g = compute_vbap_51_gains(az);
        assert!(g.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        let energy: f32 = g.iter().map(|v| v * v).sum();
        assert!((energy - 1.0).abs() <= 1.0e-3);
    }
}

#[test]
fn attenuation_thunder_delay_and_limiter_stay_finite_and_bounded() {
    let model = AttenuationModel::default();
    assert!(model.gain_for_distance(0.0).is_finite());
    assert!(model.gain_for_distance(f32::NAN).is_finite());
    assert!(model.gain_for_distance(f32::INFINITY).is_finite());
    assert!(model.gain_for_distance(2.0) >= model.gain_for_distance(10.0));

    assert_eq!(thunder_delay_ms_checked(343), Ok(1_000));
    assert!(thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1).is_err());
    assert_eq!(
        thunder_delay_ms_clamped(u64::MAX),
        thunder_delay_ms_clamped(MAX_LIGHTNING_DISTANCE_M)
    );

    let samples = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -10.0,
        10.0,
        0.25,
    ];
    for sample in samples {
        let (limited, _clipped) = peak_limit(sample, 0.9);
        assert!(limited.is_finite());
        assert!(limited.abs() <= 0.9 + 1.0e-5);
    }
}
