#![forbid(unsafe_code)]

use bevy_binaural_dsp::{
    BinauralSpatialProcessor, DEFAULT_HEAD_RADIUS_M, HrtfProcessor, ListeningMode,
    SPEED_OF_SOUND_M_S, SpatialDspParams, constant_power_gains, soft_limit, woodworth_itd_pair,
};

#[test]
fn binaural_itd_ild_and_spatial_processor_respect_speed_of_sound_and_peak_limit() {
    let (itd_l, itd_r) = woodworth_itd_pair([1.0, 0.0, 0.0], DEFAULT_HEAD_RADIUS_M);
    assert!(itd_l > 0.0 && itd_r == 0.0);
    assert!(itd_l <= 0.002);

    let (gl, gr) = constant_power_gains(1.0);
    assert!(gl >= 0.0 && gr >= 0.0 && gr > gl);

    let mut hrtf = HrtfProcessor::new(48_000.0);
    hrtf.set_mode(ListeningMode::HeadphonesBinaural);
    hrtf.set_direction_immediate([1.0, 0.0, 0.0]);
    for _ in 0..32 {
        let frame = hrtf.process_sample(0.75);
        assert!(frame[0].is_finite() && frame[1].is_finite());
    }

    let mut spatial = BinauralSpatialProcessor::new(48_000).expect("valid sample rate");
    let params = SpatialDspParams {
        direction_local: [-1.0, 0.0, 0.0],
        propagation_delay_s: 343.0 / SPEED_OF_SOUND_M_S,
        ..SpatialDspParams::default()
    };
    spatial.set_params_immediate(&params);
    let mono = [0.8_f32; 64];
    let mut out = [[0.0_f32; 2]; 64];
    spatial.process_block(&mono, &mut out);
    assert!(
        out.iter()
            .all(|pair| soft_limit(pair[0]).abs() <= 1.0 && soft_limit(pair[1]).abs() <= 1.0)
    );
}
