#![forbid(unsafe_code)]
//! G145.4 E2E QA suite for `ef-spatial-audio-director`.
//!
//! Covers Woodworth ITD symmetry & bounds, clamped attenuation under non-finite
//! distances, soft-knee peak limiting safety, and pure-integer thunder delay bounds.

use ef_spatial_audio_director::{
    AttenuationModel, MAX_LIGHTNING_DISTANCE_M, MAX_THUNDER_DELAY_MS, SpatialAudioBoundsError,
    compute_itd_seconds, compute_stereo_gains, peak_limit, thunder_delay_ms_checked,
    thunder_delay_ms_clamped,
};

#[test]
fn woodworth_itd_stereo_energy_attenuation_and_limiter_stay_safe() {
    let left = compute_itd_seconds(-std::f32::consts::FRAC_PI_2);
    let right = compute_itd_seconds(std::f32::consts::FRAC_PI_2);
    assert!(left < 0.0 && right > 0.0);
    assert!((left + right).abs() < 1e-7);
    assert_eq!(compute_itd_seconds(f32::NAN), 0.0);
    assert_eq!(compute_itd_seconds(f32::INFINITY), 0.0);

    for az in [-1.57_f32, -0.5, 0.0, 0.5, 1.57] {
        let [l, r] = compute_stereo_gains(az);
        let energy = l * l + r * r;
        assert!((energy - 1.0).abs() < 1e-5, "az={az} energy={energy}");
    }

    let model = AttenuationModel::default();
    assert!(model.gain_for_distance(f32::NAN).is_finite());
    assert!(model.gain_for_distance(-10.0) <= model.max_gain);
    assert!(model.gain_for_distance(1_000.0) >= model.min_gain);

    let (lim_nan, eng_nan) = peak_limit(f32::NAN, 0.98);
    assert_eq!(lim_nan, 0.0);
    assert!(eng_nan);
    let (lim_huge, eng_huge) = peak_limit(100.0, 0.98);
    assert!(lim_huge.is_finite() && lim_huge.abs() <= 0.98);
    assert!(eng_huge);

    assert_eq!(thunder_delay_ms_clamped(343), 1_000);
    assert_eq!(thunder_delay_ms_clamped(u64::MAX), MAX_THUNDER_DELAY_MS);
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1),
        Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m: MAX_LIGHTNING_DISTANCE_M + 1,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        })
    );
}
