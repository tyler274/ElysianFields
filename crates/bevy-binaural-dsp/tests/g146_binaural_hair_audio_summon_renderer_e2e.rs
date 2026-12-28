#![forbid(unsafe_code)]

use bevy_binaural_dsp::biquad::BiquadCoeffs;
use bevy_binaural_dsp::delay::FractionalDelayLine;
use bevy_binaural_dsp::{
    BinauralSpatialProcessor, Fdn8Reverb, HrtfAngles, HrtfProcessor, ListeningMode,
    MAX_HEAD_RADIUS_MM, SpatialDspParams, constant_power_gains, normalize_direction,
    pinna_notch_freq_hz, sanitize_sample, soft_limit, woodworth_itd_pair, woodworth_itd_seconds,
};

#[test]
fn hrtf_and_math_helpers_stay_finite_on_extreme_inputs() {
    let extremes = [
        0.0_f32,
        -0.0_f32,
        1.0e25_f32,
        -1.0e25_f32,
        f32::MAX,
        f32::MIN,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];

    for &x in &extremes {
        assert!(sanitize_sample(x).is_finite());
        let lim = soft_limit(x);
        assert!(lim.is_finite() && lim.abs() < 1.0);

        let (gl, gr) = constant_power_gains(x);
        assert!(gl.is_finite() && gr.is_finite() && gl >= 0.0 && gr >= 0.0);

        let notch = pinna_notch_freq_hz(x);
        assert!(notch.is_finite() && notch > 0.0);

        let dir = normalize_direction([x, -x, x * 0.5]);
        assert!(dir.iter().all(|v| v.is_finite()));
        let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
        assert!((len_sq - 1.0).abs() < 1.0e-4);

        let angles = HrtfAngles::from_direction([x, 0.0, -x]);
        assert!(
            angles.lateral_rad.is_finite()
                && angles.elevation_rad.is_finite()
                && angles.front_back.is_finite()
                && angles.pan.is_finite()
        );

        let itd = woodworth_itd_seconds(x, x);
        assert!(itd.is_finite() && (0.0..=0.002).contains(&itd));

        let (itl, itr) = woodworth_itd_pair([x, x, -1.0], (MAX_HEAD_RADIUS_MM as f32) * 0.01);
        assert!(itl.is_finite() && itr.is_finite() && itl <= 0.002 && itr <= 0.002);
    }
}

#[test]
fn biquad_delay_reverb_and_processors_handle_extreme_samples_and_rates() {
    for sr in [
        0.0_f32,
        -48_000.0,
        1.0e-30,
        f32::NAN,
        f32::INFINITY,
        48_000.0,
    ] {
        for f in [0.0_f32, 1.0e25, f32::MAX, f32::NAN] {
            for q in [0.0_f32, -1.0, 1.0e25, f32::NAN] {
                for coeffs in [
                    BiquadCoeffs::low_pass(sr, f, q),
                    BiquadCoeffs::high_shelf(sr, f, q, f32::MAX),
                    BiquadCoeffs::low_shelf(sr, f, q, f32::MIN),
                    BiquadCoeffs::peaking(sr, f, q, f32::NAN),
                ] {
                    assert!(
                        coeffs.b0.is_finite()
                            && coeffs.b1.is_finite()
                            && coeffs.b2.is_finite()
                            && coeffs.a1.is_finite()
                            && coeffs.a2.is_finite()
                    );
                }
            }
        }
    }

    let mut delay = FractionalDelayLine::new(64);
    for s in [0.5_f32, f32::NAN, f32::INFINITY, 1.0e25, -0.25] {
        delay.push(s);
        assert!(delay.read_hermite(f32::NAN).is_finite());
        assert!(delay.read_hermite(f32::MAX).is_finite());
        assert!(delay.read_linear(-10.0).is_finite());
        assert!(delay.read_linear(1.0e25).is_finite());
    }

    let mut hrtf = HrtfProcessor::new(f32::NAN);
    hrtf.set_head_radius_m(f32::MAX);
    hrtf.set_direction_immediate([1.0e25, f32::NAN, f32::INFINITY]);
    for mode in [
        ListeningMode::HeadphonesBinaural,
        ListeningMode::SpeakersStereo,
    ] {
        hrtf.set_mode(mode);
        for s in [0.0_f32, 1.0e25, f32::MAX, f32::NAN, f32::NEG_INFINITY, 0.25] {
            let frame = hrtf.process_sample(s);
            assert!(frame[0].is_finite() && frame[1].is_finite());
        }
    }

    let mut reverb = Fdn8Reverb::new(48_000.0);
    reverb.update_params_immediate([f32::MAX, f32::NAN, -1.0], f32::MAX, f32::NAN);
    for s in [1.0_f32, f32::MAX, f32::NAN, 1.0e25] {
        let out = reverb.process_sample(s);
        assert!(out[0].is_finite() && out[1].is_finite());
    }

    let mut spatial = BinauralSpatialProcessor::new(48_000).expect("valid sample rate");
    let params = SpatialDspParams {
        direction_local: [1.0e25, -1.0e25, f32::NAN],
        muffle_cutoff_hz: f32::NAN,
        propagation_delay_s: f32::MAX,
        doppler_ratio: f32::INFINITY,
        outdoor_factor: f32::NAN,
        ..SpatialDspParams::default()
    };
    spatial.set_params_immediate(&params);
    let mono = [0.5_f32, f32::NAN, f32::INFINITY, 1.0e25, -0.5, 0.0];
    let mut out = [[0.0_f32; 2]; 6];
    spatial.process_block(&mono, &mut out);
    assert!(
        out.iter()
            .all(|pair| pair[0].is_finite() && pair[1].is_finite())
    );
}
