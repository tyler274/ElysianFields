//! Integration tests for kinetic UI stereo SFX coupling (`KineticUiSfxKind`, `KineticSfxCue`),
//! constant-power panning, `REDUCED_MOTION` attenuation, and deterministic PCM/WAV synthesis.

use ef_audio_playback_bridge::{
    DEFAULT_SAMPLE_RATE_HZ, KineticSfxCue, KineticSfxSynthMode, KineticUiSfxKind,
    REDUCED_MOTION_FLASH_ATTENUATION_DB, REDUCED_MOTION_SFX_ATTENUATION_DB,
    constant_power_pan_gains, pan_from_yaw_delta_deg, parse_and_verify_wav_header,
    sanitize_intensity, sanitize_pan, synthesize_kinetic_sfx_pcm,
};

#[test]
fn all_kinetic_sfx_kinds_build_valid_cues_and_round_trip_json() {
    for kind in KineticUiSfxKind::ALL {
        for reduced in [false, true] {
            let cue = KineticSfxCue::from_event(kind, 0.25, 0.85, reduced);
            assert!(
                cue.is_valid(),
                "cue failed validation for {kind:?} reduced={reduced}"
            );
            cue.validate().expect("validate must succeed");

            let json = serde_json::to_string(&cue).expect("serialize cue");
            let decoded: KineticSfxCue = serde_json::from_str(&json).expect("deserialize cue");
            assert_eq!(cue, decoded);
            assert_eq!(decoded.trigger.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
        }
    }
}

#[test]
fn constant_power_stereo_pan_law_holds_across_full_domain() {
    let samples = [
        -2.5, -1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0, 2.5,
    ];
    for pan in samples {
        let (l, r) = constant_power_pan_gains(pan);
        let power = l * l + r * r;
        assert!(
            (power - 1.0).abs() < 1.0e-5,
            "constant-power violation at pan={pan}: l={l}, r={r}, power={power}"
        );
        assert!((0.0..=1.0).contains(&l));
        assert!((0.0..=1.0).contains(&r));
    }

    let (hl_l, hl_r) = constant_power_pan_gains(-1.0);
    assert!((hl_l - 1.0).abs() < 1.0e-5);
    assert!(hl_r.abs() < 1.0e-5);

    let (c_l, c_r) = constant_power_pan_gains(0.0);
    assert!((c_l - c_r).abs() < 1.0e-5);
    assert!((c_l - std::f32::consts::FRAC_1_SQRT_2).abs() < 1.0e-5);

    let (hr_l, hr_r) = constant_power_pan_gains(1.0);
    assert!(hr_l.abs() < 1.0e-5);
    assert!((hr_r - 1.0).abs() < 1.0e-5);
}

#[test]
fn non_finite_inputs_sanitize_safely() {
    assert_eq!(sanitize_pan(f32::NAN), 0.0);
    assert_eq!(sanitize_pan(f32::INFINITY), 0.0);
    assert_eq!(sanitize_pan(f32::NEG_INFINITY), 0.0);
    assert_eq!(sanitize_pan(-9.0), -1.0);
    assert_eq!(sanitize_pan(9.0), 1.0);

    assert_eq!(sanitize_intensity(f32::NAN), 0.0);
    assert_eq!(sanitize_intensity(f32::INFINITY), 0.0);
    assert_eq!(sanitize_intensity(-0.5), 0.0);
    assert_eq!(sanitize_intensity(1.75), 1.0);

    assert_eq!(pan_from_yaw_delta_deg(f32::NAN), 0.0);
    assert!((pan_from_yaw_delta_deg(90.0) - 0.5).abs() < 1.0e-6);
    assert_eq!(pan_from_yaw_delta_deg(-360.0), -1.0);

    let cue = KineticSfxCue::from_event(KineticUiSfxKind::TabWhip, f32::NAN, f32::INFINITY, false);
    assert!(cue.is_valid());
    assert_eq!(cue.pan, 0.0);
    assert_eq!(cue.intensity, 0.0);
    assert_eq!(cue.effective_linear_gain, 0.0);
}

#[test]
fn reduced_motion_soft_attenuates_gain_sweep_and_noise() {
    for kind in KineticUiSfxKind::ALL {
        let standard = KineticSfxCue::from_event(kind, 0.3, 0.9, false);
        let reduced = KineticSfxCue::from_event(kind, 0.3, 0.9, true);

        let expected_drop = if kind == KineticUiSfxKind::FlashInvert {
            REDUCED_MOTION_FLASH_ATTENUATION_DB
        } else {
            REDUCED_MOTION_SFX_ATTENUATION_DB
        };
        assert!(
            ((reduced.gain_db - standard.gain_db) - expected_drop).abs() < 1.0e-4,
            "unexpected attenuation delta for {kind:?}: std={} rm={}",
            standard.gain_db,
            reduced.gain_db
        );
        assert!(reduced.effective_linear_gain < standard.effective_linear_gain);
        assert!(reduced.duration_ms > standard.duration_ms);
        assert!(reduced.trigger.attack_ms > standard.trigger.attack_ms);
        assert!(reduced.trigger.noise_mix < standard.trigger.noise_mix);

        let std_span = (standard.trigger.end_freq_hz - standard.trigger.start_freq_hz).abs();
        let rm_span = (reduced.trigger.end_freq_hz - reduced.trigger.start_freq_hz).abs();
        assert!(rm_span < std_span);
    }

    let flash_std = synthesize_kinetic_sfx_pcm(&KineticSfxCue::from_event(
        KineticUiSfxKind::FlashInvert,
        0.0,
        1.0,
        false,
    ))
    .expect("render standard flash");
    let flash_rm = synthesize_kinetic_sfx_pcm(&KineticSfxCue::from_event(
        KineticUiSfxKind::FlashInvert,
        0.0,
        1.0,
        true,
    ))
    .expect("render reduced flash");
    assert!(flash_rm.peak_amplitude < flash_std.peak_amplitude * 0.35);
}

#[test]
fn synthesized_pcm_and_wav_are_deterministic_clean_and_pan_accurate() {
    let left_cue = KineticSfxCue::from_event(KineticUiSfxKind::ConfirmSlash, -0.9, 0.95, false);
    assert_eq!(
        left_cue.trigger.synth_mode,
        KineticSfxSynthMode::SlashAccent
    );

    let r1 = synthesize_kinetic_sfx_pcm(&left_cue).expect("first render");
    let r2 = synthesize_kinetic_sfx_pcm(&left_cue).expect("second render");
    assert_eq!(r1.wav_fnv1a_checksum, r2.wav_fnv1a_checksum);
    assert_eq!(r1.wav_bytes, r2.wav_bytes);
    assert_eq!(r1.clipped_samples, 0);
    assert_eq!(r1.nan_or_inf_samples, 0);
    assert!(r1.peak_amplitude > 0.0 && r1.peak_amplitude < 0.99);
    assert!(r1.left_rms > r1.right_rms * 4.0);

    let header = parse_and_verify_wav_header(&r1.wav_bytes).expect("valid wav header");
    assert_eq!(header.channels, 2);
    assert_eq!(header.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
    assert_eq!(header.bits_per_sample, 16);

    let right_cue = KineticSfxCue::from_event(KineticUiSfxKind::TabWhip, 0.9, 0.95, false);
    let rr = synthesize_kinetic_sfx_pcm(&right_cue).expect("right render");
    assert_eq!(rr.clipped_samples, 0);
    assert_eq!(rr.nan_or_inf_samples, 0);
    assert!(rr.right_rms > rr.left_rms * 4.0);
    assert_ne!(r1.wav_fnv1a_checksum, rr.wav_fnv1a_checksum);
}

#[test]
fn custom_sample_rate_updates_frame_count_and_rejects_out_of_range() {
    let base = KineticSfxCue::from_event(KineticUiSfxKind::HoverTick, 0.0, 0.5, false);
    let hi = base.clone().with_sample_rate(48_000).expect("48 kHz valid");
    assert_eq!(hi.trigger.sample_rate_hz, 48_000);
    assert_eq!(hi.trigger.frame_count, base.trigger.frame_count * 2);

    assert!(base.clone().with_sample_rate(4_000).is_err());
    assert!(base.with_sample_rate(192_000).is_err());
}

#[test]
fn invalid_cue_fails_validation_and_synthesis() {
    let mut bad = KineticSfxCue::from_event(KineticUiSfxKind::BackCancel, 0.0, 0.7, false);
    bad.left_gain = 1.0;
    bad.right_gain = 1.0;
    assert!(!bad.is_valid());
    assert!(synthesize_kinetic_sfx_pcm(&bad).is_err());
}
