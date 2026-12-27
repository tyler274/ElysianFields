//! Integration tests for procedural 24 kHz dynamic weather stereo audio synthesis.

use ef_audio_playback_bridge::{
    DEFAULT_SAMPLE_RATE_HZ, DripSurfaceKind, MAX_THUNDER_DISTANCE_M,
    REDUCED_MOTION_DROPLET_ATTENUATION_DB, REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB,
    SPEED_OF_SOUND_MPS, ThunderAudioEvent, WeatherAudioParams, db_to_linear,
    parse_and_verify_wav_header, synthesize_drip_foley_pcm, synthesize_rain_bed_pcm,
    synthesize_thunder_pcm, synthesize_wind_gust_pcm,
};

fn slice_peak(pcm_f32: &[f32], start_frame: usize, end_frame: usize) -> f32 {
    let lo = start_frame.saturating_mul(2).min(pcm_f32.len());
    let hi = end_frame.saturating_mul(2).min(pcm_f32.len());
    pcm_f32[lo..hi]
        .iter()
        .copied()
        .map(f32::abs)
        .fold(0.0_f32, f32::max)
}

#[test]
fn rain_bed_is_finite_bounded_monotonic_and_deterministic() {
    let levels = [0.0_f32, 0.25, 0.6, 0.95];
    let mut prev_rms = -1.0_f32;
    let mut digests = Vec::new();

    for intensity in levels {
        let params = WeatherAudioParams::new(intensity, 0.0, 0.15, false, 0.0);
        let a = synthesize_rain_bed_pcm(&params, 1_000, 0x1103_a100).expect("rain render a");
        let b = synthesize_rain_bed_pcm(&params, 1_000, 0x1103_a100).expect("rain render b");

        assert_eq!(a.wav_fnv1a_checksum, b.wav_fnv1a_checksum);
        assert_eq!(a.wav_bytes, b.wav_bytes);
        assert_eq!(a.clipped_samples, 0);
        assert_eq!(a.nan_or_inf_samples, 0);
        assert!(a.peak_amplitude < 1.0);
        assert_eq!(a.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);

        let header = parse_and_verify_wav_header(&a.wav_bytes).expect("valid wav header");
        assert_eq!(header.channels, 2);
        assert_eq!(header.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
        assert_eq!(header.bits_per_sample, 16);
        assert_eq!(header.data_bytes as usize, a.pcm_i16.len() * 2);

        let rms = a.rms();
        assert!(
            rms > prev_rms,
            "rain rms must grow monotonically: prev={prev_rms}, curr={rms} at intensity={intensity}"
        );
        prev_rms = rms;
        digests.push(a.wav_fnv1a_checksum);
    }

    assert!(prev_rms > 0.0);
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[3]);
}

#[test]
fn fog_muffle_rolls_off_high_frequency_rain_energy() {
    let open_air = WeatherAudioParams::new(0.8, 0.2, 0.0, false, 0.0);
    let thick_fog = WeatherAudioParams::new(0.8, 0.2, 0.95, false, 0.0);

    let r_open = synthesize_rain_bed_pcm(&open_air, 1_000, 0x4242_0001).expect("open rain");
    let r_fog = synthesize_rain_bed_pcm(&thick_fog, 1_000, 0x4242_0001).expect("fog rain");

    assert_eq!(r_open.clipped_samples, 0);
    assert_eq!(r_fog.clipped_samples, 0);
    assert_eq!(r_open.nan_or_inf_samples, 0);
    assert_eq!(r_fog.nan_or_inf_samples, 0);
    assert!(
        r_fog.high_freq_ratio() < r_open.high_freq_ratio() * 0.65,
        "expected strong high-frequency rolloff under fog_muffle: open_ratio={}, fog_ratio={}",
        r_open.high_freq_ratio(),
        r_fog.high_freq_ratio()
    );
}

#[test]
fn wind_gust_scales_with_strength_and_stereo_pan() {
    let calm = WeatherAudioParams::new(0.0, 0.0, 0.1, false, 0.0);
    let breeze = WeatherAudioParams::new(0.0, 0.35, 0.1, false, -0.85);
    let gale = WeatherAudioParams::new(0.0, 0.95, 0.1, false, 0.85);

    let r_calm = synthesize_wind_gust_pcm(&calm, 1_500, 0x7777_0001).expect("calm wind");
    let r_breeze = synthesize_wind_gust_pcm(&breeze, 1_500, 0x7777_0001).expect("breeze wind");
    let r_gale = synthesize_wind_gust_pcm(&gale, 1_500, 0x7777_0001).expect("gale wind");

    assert_eq!(r_calm.rms(), 0.0);
    assert!(r_breeze.rms() > 0.01);
    assert!(r_gale.rms() > r_breeze.rms() * 1.5);
    assert!(r_breeze.left_rms > r_breeze.right_rms);
    assert!(r_gale.right_rms > r_gale.left_rms);
    assert_eq!(r_gale.clipped_samples, 0);
    assert_eq!(r_gale.nan_or_inf_samples, 0);
    assert!(r_gale.peak_amplitude < 1.0);
}

#[test]
fn thunder_validates_speed_of_sound_delay_and_bounds() {
    let valid = ThunderAudioEvent::from_distance(686.0, 0.85, -0.4);
    assert!((valid.delay_s - 2.0).abs() < 1.0e-4);
    assert!((valid.expected_delay_s() - 686.0 / SPEED_OF_SOUND_MPS).abs() < 1.0e-5);
    valid.validate().expect("valid thunder event");

    let bad_delay = ThunderAudioEvent {
        distance_m: 686.0,
        delay_s: 0.25,
        peak_intensity: 0.85,
        pan: 0.0,
    };
    assert!(bad_delay.validate().is_err());
    assert!(synthesize_thunder_pcm(&bad_delay, 1_000, false, 1).is_err());

    let bad_dist = ThunderAudioEvent {
        distance_m: MAX_THUNDER_DISTANCE_M + 100.0,
        delay_s: (MAX_THUNDER_DISTANCE_M + 100.0) / SPEED_OF_SOUND_MPS,
        peak_intensity: 0.5,
        pan: 0.0,
    };
    assert!(bad_dist.validate().is_err());
}

#[test]
fn close_vs_distant_thunder_scales_crack_and_spectral_brightness() {
    let close = ThunderAudioEvent::from_distance(60.0, 0.95, 0.2);
    let far = ThunderAudioEvent::from_distance(3_430.0, 0.95, 0.2);

    assert!(far.delay_s > close.delay_s * 50.0);

    let r_close = synthesize_thunder_pcm(&close, 2_000, false, 0x9999_0001).expect("close thunder");
    let r_far = synthesize_thunder_pcm(&far, 2_000, false, 0x9999_0001).expect("far thunder");

    assert_eq!(r_close.clipped_samples, 0);
    assert_eq!(r_far.clipped_samples, 0);
    assert_eq!(r_close.nan_or_inf_samples, 0);
    assert_eq!(r_far.nan_or_inf_samples, 0);

    // First 120 ms captures the initial crack transient.
    let crack_frames = (120 * DEFAULT_SAMPLE_RATE_HZ as usize) / 1_000;
    let close_crack = slice_peak(&r_close.pcm_f32, 0, crack_frames);
    let far_crack = slice_peak(&r_far.pcm_f32, 0, crack_frames);

    assert!(
        close_crack > far_crack * 3.0,
        "close crack should far exceed distant crack: close={close_crack}, far={far_crack}"
    );
    assert!(
        r_far.high_freq_ratio() < r_close.high_freq_ratio() * 0.6,
        "distant thunder must be darker: close_hf={}, far_hf={}",
        r_close.high_freq_ratio(),
        r_far.high_freq_ratio()
    );
    assert_ne!(r_close.wav_fnv1a_checksum, r_far.wav_fnv1a_checksum);
}

#[test]
fn reduced_motion_softens_thunder_crack_by_at_least_6_db() {
    let close = ThunderAudioEvent::from_distance(45.0, 0.95, 0.0);
    let r_std = synthesize_thunder_pcm(&close, 1_500, false, 0xabcd_0101).expect("std thunder");
    let r_rm = synthesize_thunder_pcm(&close, 1_500, true, 0xabcd_0101).expect("rm thunder");

    // Crack window covers first 90 ms before rolling rumble dominates.
    let crack_frames = (90 * DEFAULT_SAMPLE_RATE_HZ as usize) / 1_000;
    let std_crack_peak = slice_peak(&r_std.pcm_f32, 0, crack_frames);
    let rm_crack_peak = slice_peak(&r_rm.pcm_f32, 0, crack_frames);

    let max_allowed_ratio = db_to_linear(-6.0);
    const { assert!(REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB <= -6.0) };
    assert!(
        rm_crack_peak <= std_crack_peak * max_allowed_ratio,
        "REDUCED_MOTION crack peak must attenuate >= 6 dB: std={std_crack_peak}, rm={rm_crack_peak}, ratio={}",
        rm_crack_peak / std_crack_peak.max(1.0e-6)
    );
    assert_eq!(r_rm.clipped_samples, 0);
    assert_eq!(r_rm.nan_or_inf_samples, 0);
}

#[test]
fn drip_foley_covers_all_surfaces_and_softens_under_reduced_motion() {
    let std_params = WeatherAudioParams::new(0.75, 0.2, 0.1, false, -0.35);
    let rm_params = WeatherAudioParams::new(0.75, 0.2, 0.1, true, -0.35);

    let mut digests = Vec::new();
    let mut ratios = Vec::new();

    for surface in DripSurfaceKind::ALL {
        let r_std =
            synthesize_drip_foley_pcm(&std_params, surface, 1_200, 0x5555_0042).expect("drip std");
        let r_rm =
            synthesize_drip_foley_pcm(&rm_params, surface, 1_200, 0x5555_0042).expect("drip rm");

        assert_eq!(r_std.clipped_samples, 0);
        assert_eq!(r_rm.clipped_samples, 0);
        assert_eq!(r_std.nan_or_inf_samples, 0);
        assert_eq!(r_rm.nan_or_inf_samples, 0);
        assert!(r_std.rms() > 0.005);
        assert!(
            r_rm.peak_amplitude
                <= r_std.peak_amplitude * db_to_linear(REDUCED_MOTION_DROPLET_ATTENUATION_DB + 0.5),
            "drip reduced_motion failed for {}: std={}, rm={}",
            surface.as_str(),
            r_std.peak_amplitude,
            r_rm.peak_amplitude
        );

        let header = parse_and_verify_wav_header(&r_std.wav_bytes).expect("valid drip wav");
        assert_eq!(header.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
        digests.push(r_std.wav_fnv1a_checksum);
        ratios.push(r_std.high_freq_ratio());
    }

    // Distinct surfaces produce distinct deterministic waveforms.
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
    // Neckline cloth runoff should be softer/darker than metallic armor plate ticks.
    assert!(ratios[2] < ratios[1]);
}

#[test]
fn non_finite_weather_params_sanitize_cleanly_and_invalid_rejected() {
    let raw = WeatherAudioParams::new(f32::NAN, f32::INFINITY, -2.0, false, f32::NEG_INFINITY);
    assert!(raw.is_valid());
    assert_eq!(raw.rain_intensity, 0.0);
    assert_eq!(raw.wind_strength, 0.0);
    assert_eq!(raw.fog_muffle, 0.0);
    assert_eq!(raw.pan, 0.0);

    let bad = WeatherAudioParams {
        rain_intensity: f32::NAN,
        wind_strength: 0.2,
        fog_muffle: 0.1,
        reduced_motion: false,
        pan: 0.0,
    };
    assert!(synthesize_rain_bed_pcm(&bad, 500, 1).is_err());
    assert!(synthesize_wind_gust_pcm(&bad, 500, 1).is_err());
    assert!(synthesize_drip_foley_pcm(&bad, DripSurfaceKind::EaveStone, 500, 1).is_err());
    assert!(synthesize_rain_bed_pcm(&raw, 10, 1).is_err());
}

#[test]
fn print_deterministic_reference_metrics() {
    let rain =
        synthesize_rain_bed_pcm(&WeatherAudioParams::downpour(), 1_000, 0x1103_0001).expect("rain");
    let wind = synthesize_wind_gust_pcm(&WeatherAudioParams::downpour(), 1_000, 0x1103_0002)
        .expect("wind");
    let thunder_close = synthesize_thunder_pcm(
        &ThunderAudioEvent::from_distance(85.0, 0.9, -0.2),
        1_500,
        false,
        0x1103_0003,
    )
    .expect("thunder close");
    let thunder_rm = synthesize_thunder_pcm(
        &ThunderAudioEvent::from_distance(85.0, 0.9, -0.2),
        1_500,
        true,
        0x1103_0003,
    )
    .expect("thunder rm");
    let drip = synthesize_drip_foley_pcm(
        &WeatherAudioParams::downpour(),
        DripSurfaceKind::NecklineCloth,
        1_000,
        0x1103_0004,
    )
    .expect("drip");

    for r in [&rain, &wind, &thunder_close, &thunder_rm, &drip] {
        assert_eq!(r.clipped_samples, 0);
        assert_eq!(r.nan_or_inf_samples, 0);
        println!(
            "metric label={} frames={} rms={:.5} peak={:.5} hf_ratio={:.5} fnv1a={:#018x}",
            r.label,
            r.frame_count,
            r.rms(),
            r.peak_amplitude,
            r.high_freq_ratio(),
            r.wav_fnv1a_checksum
        );
    }
}
