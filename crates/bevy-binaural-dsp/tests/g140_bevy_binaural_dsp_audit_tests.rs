//! Focused audit regression tests for `bevy-binaural-dsp`.
//!
//! Covers invalid/non-finite sample-rate guards across biquad, TPT one-pole,
//! HRTF, and FDN-8 reverb; `FractionalDelayLine::new` overflow cap; NaN
//! guards in `head_shadow_filter` and `pinna_notch_freq_hz`; and early-tap
//! overflow/non-finite resilience in `BinauralSpatialProcessor`.

#![forbid(unsafe_code)]

use bevy_binaural_dsp::biquad::{BiquadCoeffs, TptOnePole};
use bevy_binaural_dsp::delay::{FractionalDelayLine, MAX_DELAY_SAMPLES};
use bevy_binaural_dsp::hrtf::{HrtfProcessor, head_shadow_filter, pinna_notch_freq_hz};
use bevy_binaural_dsp::reverb::Fdn8Reverb;
use bevy_binaural_dsp::{BinauralSpatialProcessor, EarlyTapDsp, MAX_EARLY_TAPS, SpatialDspParams};

#[test]
fn biquad_and_tpt_one_pole_handle_invalid_sample_rates_and_freqs() {
    for bad_sr in [
        0.0_f32,
        -48_000.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        assert_eq!(
            BiquadCoeffs::low_pass(bad_sr, 1_000.0, 0.707),
            BiquadCoeffs::identity()
        );
        assert_eq!(
            BiquadCoeffs::high_shelf(bad_sr, 2_000.0, 0.707, -6.0),
            BiquadCoeffs::identity()
        );
        assert_eq!(
            BiquadCoeffs::low_shelf(bad_sr, 300.0, 0.707, 4.0),
            BiquadCoeffs::identity()
        );
        assert_eq!(
            BiquadCoeffs::peaking(bad_sr, 1_200.0, 1.5, -9.0),
            BiquadCoeffs::identity()
        );
        assert_eq!(BiquadCoeffs::identity().magnitude_at(1_000.0, bad_sr), 0.0);

        let mut lp = TptOnePole::new(bad_sr, 1_000.0);
        let y = lp.process(1.0);
        assert!(y.is_finite());
    }

    assert_eq!(
        BiquadCoeffs::identity().magnitude_at(f32::NAN, 48_000.0),
        0.0
    );
    assert_eq!(
        BiquadCoeffs::identity().magnitude_at(f32::INFINITY, 48_000.0),
        0.0
    );

    let mut lp = TptOnePole::new(48_000.0, f32::NAN);
    let y = lp.process(0.5);
    assert!(y.is_finite() && y.abs() > 0.0);
}

#[test]
fn delay_line_caps_extreme_length_and_sanitizes_fractional_reads() {
    let mut line = FractionalDelayLine::new(usize::MAX);
    assert_eq!(line.max_delay_samples(), MAX_DELAY_SAMPLES as f32);
    line.push(0.5);
    line.push(f32::NAN);
    line.push(f32::INFINITY);
    let r = line.read_hermite(0.5);
    assert!(r.is_finite());
    assert!(line.read_hermite(f32::NAN).is_finite());
    assert!(line.read_linear(f32::INFINITY).is_finite());
}

#[test]
fn hrtf_and_reverb_sanitize_non_finite_sample_rates_and_angles() {
    let (shelf, broad) = head_shadow_filter(48_000.0, f32::NAN, true);
    assert_eq!(shelf, BiquadCoeffs::identity());
    assert_eq!(broad, 1.0);

    let notch = pinna_notch_freq_hz(f32::NAN);
    assert!(notch.is_finite() && (5_000.0..=10_500.0).contains(&notch));

    for bad_sr in [0.0_f32, -48_000.0, f32::NAN, f32::INFINITY] {
        let mut hrtf = HrtfProcessor::new(bad_sr);
        hrtf.set_direction_immediate([1.0, 0.0, 0.0]);
        let mut saw_nonzero = false;
        for i in 0..32 {
            let out = hrtf.process_sample(if i == 0 { 0.5 } else { 0.0 });
            assert!(out[0].is_finite() && out[1].is_finite());
            if out[0].abs() > 1.0e-5 || out[1].abs() > 1.0e-5 {
                saw_nonzero = true;
            }
        }
        assert!(saw_nonzero, "hrtf silenced under bad sample rate {bad_sr}");

        let mut reverb = Fdn8Reverb::new(bad_sr);
        reverb.update_params_immediate([f32::NAN, f32::INFINITY, -1.0], f32::NAN, f32::NAN);
        let out = reverb.process_sample(0.5);
        assert!(out[0].is_finite() && out[1].is_finite());
    }
}

#[test]
fn processor_caps_excess_early_taps_and_sanitizes_extreme_tap_params() {
    let mut proc = BinauralSpatialProcessor::new(48_000).expect("48k processor");
    let taps = vec![
        EarlyTapDsp {
            delay_s: f32::INFINITY,
            direction_local: [f32::NAN, f32::INFINITY, 0.0],
            gain: [f32::INFINITY, 1.0, f32::NAN],
        };
        MAX_EARLY_TAPS + 10
    ];
    proc.set_params_immediate(&SpatialDspParams {
        early_taps: taps,
        rt60_s: [f32::NAN, f32::INFINITY, -5.0],
        room_volume_m3: f32::NEG_INFINITY,
        outdoor_factor: f32::NAN,
        ..SpatialDspParams::default()
    });
    assert_eq!(proc.active_tap_count(), MAX_EARLY_TAPS);

    let mono = vec![0.4_f32; 128];
    let mut stereo = vec![[0.0_f32; 2]; 128];
    proc.process_block(&mono, &mut stereo);
    for frame in &stereo {
        assert!(frame[0].is_finite() && frame[1].is_finite());
        assert!(frame[0].abs() < 1.0 && frame[1].abs() < 1.0);
    }
}
