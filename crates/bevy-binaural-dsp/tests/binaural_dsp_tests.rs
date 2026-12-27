//! Integration tests for `bevy-binaural-dsp`.

#![forbid(unsafe_code)]

use std::f32::consts::PI;

use bevy_binaural_dsp::{
    BinauralSpatialProcessor, DEFAULT_HEAD_RADIUS_M, EarlyTapDsp, ListeningMode, MAX_EARLY_TAPS,
    SpatialDspParams, woodworth_itd_seconds,
};

fn dry_params(direction_local: [f32; 3]) -> SpatialDspParams {
    SpatialDspParams {
        direction_local,
        direct_gain: [1.0, 1.0, 1.0],
        muffle_cutoff_hz: 20_000.0,
        propagation_delay_s: 0.0,
        doppler_ratio: 1.0,
        early_taps: Vec::new(),
        rt60_s: [0.3, 0.3, 0.3],
        room_volume_m3: 100.0,
        outdoor_factor: 1.0,
    }
}

fn render_impulse(
    sample_rate_hz: u32,
    mode: ListeningMode,
    params: &SpatialDspParams,
    frames: usize,
) -> Vec<[f32; 2]> {
    let mut proc = BinauralSpatialProcessor::new(sample_rate_hz).expect("valid sample rate");
    proc.set_listening_mode(mode);
    proc.set_params_immediate(params);

    let mut input = vec![0.0_f32; frames];
    input[0] = 0.8;
    let mut output = vec![[0.0_f32; 2]; frames];
    proc.process_block(&input, &mut output);
    output
}

fn dft_magnitude_db(signal: &[f32], freq_hz: f32, sample_rate_hz: f32) -> f32 {
    let mut re = 0.0_f32;
    let mut im = 0.0_f32;
    let w = 2.0 * PI * freq_hz / sample_rate_hz;
    for (n, &s) in signal.iter().enumerate() {
        let angle = w * n as f32;
        re += s * angle.cos();
        im -= s * angle.sin();
    }
    let mag = (re * re + im * im).sqrt().max(1.0e-9);
    20.0 * mag.log10()
}

fn onset_sample(signal: &[f32], frac_of_peak: f32) -> usize {
    let peak = signal.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
    let threshold = peak * frac_of_peak;
    signal
        .iter()
        .position(|s| s.abs() >= threshold)
        .unwrap_or(0)
}

fn cross_corr_lag(left: &[f32], right: &[f32], max_lag: isize) -> isize {
    let len = left.len().min(right.len());
    let mut best_lag = 0_isize;
    let mut best_score = f32::NEG_INFINITY;
    for lag in -max_lag..=max_lag {
        let mut acc = 0.0_f32;
        for (i, &lv) in left.iter().enumerate().take(len) {
            let j = i as isize + lag;
            if j >= 0 && (j as usize) < len {
                acc += lv * right[j as usize];
            }
        }
        if acc > best_score {
            best_score = acc;
            best_lag = lag;
        }
    }
    best_lag
}

fn rms_slice(stereo: &[[f32; 2]], start: usize, end: usize) -> f32 {
    let slice = &stereo[start.min(stereo.len())..end.min(stereo.len())];
    if slice.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = slice.iter().map(|[l, r]| 0.5 * (l * l + r * r)).sum();
    (sum_sq / slice.len() as f32).sqrt()
}

#[derive(Clone)]
struct Xorshift64(u64);

impl Xorshift64 {
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        let unit = (x >> 40) as f32 / (1u32 << 24) as f32;
        unit * 2.0 - 1.0
    }
}

#[test]
fn hard_left_and_right_woodworth_itd_and_ild_48k() {
    let fs = 48_000_u32;
    let expected_itd_s = woodworth_itd_seconds(std::f32::consts::FRAC_PI_2, DEFAULT_HEAD_RADIUS_M);
    let expected_itd_ms = expected_itd_s * 1000.0;
    let expected_samples = expected_itd_s * fs as f32;
    assert!(
        (0.5..=0.7).contains(&expected_itd_ms),
        "expected Woodworth ITD in 0.5..=0.7 ms, got {expected_itd_ms:.4} ms"
    );

    let left_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params([-1.0, 0.0, 0.0]),
        512,
    );
    let right_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params([1.0, 0.0, 0.0]),
        512,
    );

    let left_l: Vec<f32> = left_ir.iter().map(|f| f[0]).collect();
    let left_r: Vec<f32> = left_ir.iter().map(|f| f[1]).collect();
    let right_l: Vec<f32> = right_ir.iter().map(|f| f[0]).collect();
    let right_r: Vec<f32> = right_ir.iter().map(|f| f[1]).collect();

    // Positive lag means right channel lags behind left channel.
    let lag_left_src = cross_corr_lag(&left_l, &left_r, 64);
    let lag_right_src = cross_corr_lag(&right_l, &right_r, 64);
    let onset_diff_left =
        onset_sample(&left_r, 0.25) as isize - onset_sample(&left_l, 0.25) as isize;
    let onset_diff_right =
        onset_sample(&right_l, 0.25) as isize - onset_sample(&right_r, 0.25) as isize;

    let lf_ild_db =
        dft_magnitude_db(&left_l, 250.0, fs as f32) - dft_magnitude_db(&left_r, 250.0, fs as f32);
    let hf_ild_db = dft_magnitude_db(&left_l, 4_000.0, fs as f32)
        - dft_magnitude_db(&left_r, 4_000.0, fs as f32);

    println!(
        "ITD/ILD @ 48 kHz: theory={expected_itd_ms:.4} ms ({expected_samples:.2} samp) \
         | left_src xcorr_lag={lag_left_src} onset_diff={onset_diff_left} \
         | right_src xcorr_lag={lag_right_src} onset_diff={onset_diff_right} \
         | LF_ILD@250Hz={lf_ild_db:.2} dB HF_ILD@4kHz={hf_ild_db:.2} dB"
    );

    // Exact sign and magnitude (~31.5 samples at 48 kHz).
    assert!(lag_left_src > 24 && lag_left_src < 38);
    assert!(lag_right_src < -24 && lag_right_src > -38);
    assert_eq!(lag_left_src, -lag_right_src);
    assert!((onset_diff_left as f32 - expected_samples).abs() <= 3.0);
    assert!((onset_diff_right as f32 - expected_samples).abs() <= 3.0);

    // Head-shadow ILD: strong HF attenuation contralateral, mild LF diffraction.
    assert!(
        hf_ild_db > 8.0,
        "expected HF ILD > 8 dB, got {hf_ild_db:.2} dB"
    );
    assert!(
        lf_ild_db.abs() < 3.0,
        "expected LF ILD < 3 dB, got {lf_ild_db:.2} dB"
    );
    assert!(hf_ild_db > lf_ild_db + 6.0);
}

#[test]
fn woodworth_itd_scales_correctly_at_24k() {
    let fs = 24_000_u32;
    let right_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params([1.0, 0.0, 0.0]),
        256,
    );
    let l: Vec<f32> = right_ir.iter().map(|f| f[0]).collect();
    let r: Vec<f32> = right_ir.iter().map(|f| f[1]).collect();
    let lag = cross_corr_lag(&l, &r, 32);
    let expected =
        woodworth_itd_seconds(std::f32::consts::FRAC_PI_2, DEFAULT_HEAD_RADIUS_M) * fs as f32;
    println!("ITD @ 24 kHz: theory={expected:.2} samp | measured xcorr_lag={lag}");
    assert!(lag < 0);
    assert!(((-lag) as f32 - expected).abs() <= 2.5);
}

#[test]
fn front_vs_rear_pinna_spectral_coloration() {
    let fs = 48_000_u32;
    let front_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params([0.0, 0.0, -1.0]),
        512,
    );
    let rear_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params([0.0, 0.0, 1.0]),
        512,
    );

    let front_l: Vec<f32> = front_ir.iter().map(|f| f[0]).collect();
    let rear_l: Vec<f32> = rear_ir.iter().map(|f| f[0]).collect();

    let front_3k5 = dft_magnitude_db(&front_l, 3_500.0, fs as f32);
    let rear_3k5 = dft_magnitude_db(&rear_l, 3_500.0, fs as f32);
    let front_9k = dft_magnitude_db(&front_l, 9_000.0, fs as f32);
    let rear_9k = dft_magnitude_db(&rear_l, 9_000.0, fs as f32);

    println!(
        "Front/Rear pinna: 3.5kHz front={front_3k5:.2} dB rear={rear_3k5:.2} dB (diff={:.2} dB) \
         | 9kHz front={front_9k:.2} dB rear={rear_9k:.2} dB (diff={:.2} dB)",
        front_3k5 - rear_3k5,
        front_9k - rear_9k
    );

    assert!(front_3k5 - rear_3k5 > 5.0);
    assert!(front_9k - rear_9k > 4.0);
}

#[test]
fn low_vs_high_elevation_pinna_hf_ratio() {
    let fs = 48_000_u32;
    let low_rad = -45.0_f32.to_radians();
    let high_rad = 60.0_f32.to_radians();
    let low_dir = [0.0, low_rad.sin(), -low_rad.cos()];
    let high_dir = [0.0, high_rad.sin(), -high_rad.cos()];

    let low_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params(low_dir),
        512,
    );
    let high_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &dry_params(high_dir),
        512,
    );
    let low_l: Vec<f32> = low_ir.iter().map(|f| f[0]).collect();
    let high_l: Vec<f32> = high_ir.iter().map(|f| f[0]).collect();

    // Notch is ~6.375 kHz at -45 deg and ~9.583 kHz at +60 deg.
    let low_at_low_notch = dft_magnitude_db(&low_l, 6_375.0, fs as f32);
    let low_at_high_notch = dft_magnitude_db(&low_l, 9_583.0, fs as f32);
    let high_at_low_notch = dft_magnitude_db(&high_l, 6_375.0, fs as f32);
    let high_at_high_notch = dft_magnitude_db(&high_l, 9_583.0, fs as f32);

    let low_ratio_db = low_at_high_notch - low_at_low_notch;
    let high_ratio_db = high_at_high_notch - high_at_low_notch;

    println!(
        "Elevation pinna ratio (9.58k - 6.38k): -45deg={low_ratio_db:.2} dB \
         | +60deg={high_ratio_db:.2} dB (delta={:.2} dB)",
        low_ratio_db - high_ratio_db
    );

    assert!(low_ratio_db > 5.0, "expected notch at 6.4 kHz for -45 deg");
    assert!(
        high_ratio_db < -5.0,
        "expected notch at 9.6 kHz for +60 deg"
    );
    assert!((low_ratio_db - high_ratio_db) > 15.0);
}

#[test]
fn occluded_wall_vs_open_los_muffles_hf() {
    let fs = 48_000_u32;
    let mut occluded = dry_params([0.0, 0.0, -1.0]);
    occluded.muffle_cutoff_hz = 600.0;
    let mut open = dry_params([0.0, 0.0, -1.0]);
    open.muffle_cutoff_hz = 16_000.0;

    let occ_ir = render_impulse(fs, ListeningMode::HeadphonesBinaural, &occluded, 512);
    let open_ir = render_impulse(fs, ListeningMode::HeadphonesBinaural, &open, 512);
    let occ_l: Vec<f32> = occ_ir.iter().map(|f| f[0]).collect();
    let open_l: Vec<f32> = open_ir.iter().map(|f| f[0]).collect();

    let lf_diff =
        dft_magnitude_db(&open_l, 200.0, fs as f32) - dft_magnitude_db(&occ_l, 200.0, fs as f32);
    let hf_diff = dft_magnitude_db(&open_l, 4_000.0, fs as f32)
        - dft_magnitude_db(&occ_l, 4_000.0, fs as f32);

    println!(
        "Occlusion (600 Hz vs 16 kHz): LF_diff@200Hz={lf_diff:.2} dB | HF_diff@4kHz={hf_diff:.2} dB"
    );
    assert!(lf_diff.abs() < 2.0);
    assert!(
        hf_diff > 25.0,
        "expected strong 4th-order HF attenuation, got {hf_diff:.2} dB"
    );
}

#[test]
fn reverb_tail_monotonic_and_ten_second_noise_stability() {
    let fs = 48_000_u32;
    let total_frames = fs as usize * 2;

    let outdoor_params = SpatialDspParams {
        rt60_s: [3.2, 3.2, 3.2],
        room_volume_m3: 12_000.0,
        outdoor_factor: 1.0,
        ..SpatialDspParams::default()
    };
    let small_params = SpatialDspParams {
        rt60_s: [0.25, 0.25, 0.25],
        room_volume_m3: 45.0,
        outdoor_factor: 0.0,
        ..SpatialDspParams::default()
    };
    let cathedral_params = SpatialDspParams {
        rt60_s: [3.2, 3.2, 3.2],
        room_volume_m3: 12_000.0,
        outdoor_factor: 0.0,
        ..SpatialDspParams::default()
    };

    let outdoor_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &outdoor_params,
        total_frames,
    );
    let small_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &small_params,
        total_frames,
    );
    let cathedral_ir = render_impulse(
        fs,
        ListeningMode::HeadphonesBinaural,
        &cathedral_params,
        total_frames,
    );

    // Measure late tail RMS from 0.25 s to 1.5 s.
    let start = fs as usize / 4;
    let end = fs as usize * 3 / 2;
    let outdoor_rms = rms_slice(&outdoor_ir, start, end);
    let small_rms = rms_slice(&small_ir, start, end);
    let cathedral_rms = rms_slice(&cathedral_ir, start, end);

    println!(
        "Reverb tail RMS [0.25s..1.5s]: outdoor={outdoor_rms:.6} \
         | small_dry(0.25s)={small_rms:.6} | cathedral(3.2s)={cathedral_rms:.6}"
    );
    assert!(outdoor_rms < 1.0e-5);
    assert!(small_rms > outdoor_rms);
    assert!(cathedral_rms > small_rms * 5.0);

    // Feed 10 seconds of white noise into cathedral reverb and verify bounded stability.
    let mut proc = BinauralSpatialProcessor::new(fs).expect("valid sample rate");
    proc.set_params_immediate(&cathedral_params);
    let mut rng = Xorshift64(0xDEAD_BEEF_CAFE_BABE);
    let block = 512;
    let mut mono = vec![0.0_f32; block];
    let mut stereo = vec![[0.0_f32; 2]; block];
    let mut peak = 0.0_f32;
    let mut last_sec_sq = 0.0_f64;
    let mut last_sec_n = 0_usize;
    let ten_sec_blocks = (fs as usize * 10) / block;

    for b in 0..ten_sec_blocks {
        for s in &mut mono {
            *s = rng.next_f32() * 0.5;
        }
        proc.process_block(&mono, &mut stereo);
        for &[l, r] in &stereo {
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
            peak = peak.max(l.abs()).max(r.abs());
            if b >= ten_sec_blocks - (fs as usize / block) {
                last_sec_sq += (l as f64 * l as f64 + r as f64 * r as f64) * 0.5;
                last_sec_n += 1;
            }
        }
    }
    let last_sec_rms = (last_sec_sq / last_sec_n as f64).sqrt();
    println!("10s cathedral white-noise soak: peak={peak:.4} last_sec_rms={last_sec_rms:.4}");
    assert!(peak <= 1.0);
    assert!(last_sec_rms < 0.7);
}

#[test]
fn speakers_stereo_vs_headphones_binaural_timing_and_phase() {
    let fs = 48_000_u32;
    let params = dry_params([0.5, 0.0, -0.866_025_4]); // 30 deg right

    let hp_ir = render_impulse(fs, ListeningMode::HeadphonesBinaural, &params, 512);
    let sp_ir = render_impulse(fs, ListeningMode::SpeakersStereo, &params, 512);

    let hp_l: Vec<f32> = hp_ir.iter().map(|f| f[0]).collect();
    let hp_r: Vec<f32> = hp_ir.iter().map(|f| f[1]).collect();
    let sp_l: Vec<f32> = sp_ir.iter().map(|f| f[0]).collect();
    let sp_r: Vec<f32> = sp_ir.iter().map(|f| f[1]).collect();

    let hp_lag = cross_corr_lag(&hp_l, &hp_r, 64);
    let sp_lag = cross_corr_lag(&sp_l, &sp_r, 64);

    println!("30deg right lag: HeadphonesBinaural={hp_lag} samp | SpeakersStereo={sp_lag} samp");
    assert_eq!(sp_lag, 0, "speakers mode must have zero cross-ear ITD lag");
    assert!(
        hp_lag < -10,
        "headphones mode must exhibit negative lag (right leads left)"
    );
}

#[test]
fn early_reflections_spatialize_and_cap_at_16() {
    let fs = 48_000_u32;
    let mut taps = Vec::new();
    for i in 0..24 {
        taps.push(EarlyTapDsp {
            delay_s: 0.015 + i as f32 * 0.004,
            direction_local: if i % 2 == 0 {
                [-1.0, 0.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            },
            gain: [0.35, 0.30, 0.25],
        });
    }
    let mut params = dry_params([0.0, 0.0, -1.0]);
    params.early_taps = taps;

    let mut proc = BinauralSpatialProcessor::new(fs).expect("valid sample rate");
    proc.set_params_immediate(&params);
    assert_eq!(proc.active_tap_count(), MAX_EARLY_TAPS);

    let mut mono = vec![0.0_f32; 8_192];
    mono[0] = 0.7;
    let mut stereo = vec![[0.0_f32; 2]; 8_192];
    proc.process_block(&mono, &mut stereo);

    // First tap arrives at 15 ms (720 samples) from hard left (-X).
    let tap_window = &stereo[700..770];
    let left_e: f32 = tap_window.iter().map(|f| f[0] * f[0]).sum();
    let right_e: f32 = tap_window.iter().map(|f| f[1] * f[1]).sum();
    println!("First early tap energy @ 15 ms (left): L={left_e:.5} R={right_e:.5}");
    assert!(left_e > right_e * 1.5);
}

#[test]
fn extreme_and_degenerate_inputs_never_panic_or_emit_non_finite() {
    let fs = 48_000_u32;
    let mut proc = BinauralSpatialProcessor::new(fs).expect("valid sample rate");

    let bad_params = SpatialDspParams {
        direction_local: [0.0, 0.0, 0.0],
        direct_gain: [1000.0, f32::INFINITY, f32::NAN],
        muffle_cutoff_hz: -100.0,
        propagation_delay_s: f32::INFINITY,
        doppler_ratio: 99.0,
        early_taps: vec![EarlyTapDsp {
            delay_s: f32::NAN,
            direction_local: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            gain: [f32::INFINITY, -10.0, f32::NAN],
        }],
        rt60_s: [0.0, -5.0, f32::NAN],
        room_volume_m3: f32::INFINITY,
        outdoor_factor: 42.0,
    };
    proc.set_params_immediate(&bad_params);

    let mono = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1.0e20,
        -1.0e20,
        0.5,
        -0.5,
        0.0,
    ];
    let mut stereo = vec![[0.0_f32; 2]; mono.len()];
    for _ in 0..16 {
        proc.process_block(&mono, &mut stereo);
        for &[l, r] in &stereo {
            assert!(
                l.is_finite() && r.is_finite(),
                "non-finite output ({l}, {r})"
            );
            assert!(
                l.abs() <= 1.0 && r.abs() <= 1.0,
                "clipped output ({l}, {r})"
            );
        }
    }

    assert!(BinauralSpatialProcessor::new(0).is_err());
    assert!(BinauralSpatialProcessor::new(1_000_000).is_err());
}
