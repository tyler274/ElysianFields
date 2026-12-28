#![forbid(unsafe_code)]

use bevy_raytraced_audio::{
    AcousticBands, SPEED_OF_SOUND_MPS, compute_distance_gain, compute_muffle_cutoff_hz,
    compute_propagation_delay_s,
};

#[test]
fn raytraced_audio_propagation_delay_and_distance_lpf_match_physical_bounds() {
    for d in [1.0_f32, 343.0, 686.0, 1_715.0] {
        let dt = compute_propagation_delay_s(d);
        assert!(dt.is_finite());
        assert!((dt - d / SPEED_OF_SOUND_MPS).abs() < 1.0e-5);
    }

    let g_near = compute_distance_gain(2.0, 1.0);
    let g_far = compute_distance_gain(200.0, 1.0);
    assert!(g_near.is_finite() && g_far.is_finite() && g_near > g_far);

    let lpf_open = compute_muffle_cutoff_hz(AcousticBands::new(1.0, 1.0, 1.0));
    let lpf_wall = compute_muffle_cutoff_hz(AcousticBands::new(0.8, 0.4, 0.1));
    assert!(lpf_open.is_finite() && lpf_wall.is_finite() && lpf_open > lpf_wall);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e25, f32::MAX] {
        assert!(compute_propagation_delay_s(bad).is_finite());
        assert!(compute_distance_gain(bad, bad).is_finite());
        assert!(compute_muffle_cutoff_hz(AcousticBands::new(bad, bad, bad)).is_finite());
    }
}
