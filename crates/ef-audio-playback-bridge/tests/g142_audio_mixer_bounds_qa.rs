//! G142.30 QA test suite for `ef-audio-playback-bridge`:
//! - Lossless RIFF/WAV PCM s16le encoding and strict header validation bounds
//! - Non-finite sample clamping / NaN rejection in limiter, panner, and mixer
//! - Commercial voice fallback UUID enforcement (`00613a3b-6460-4b4c-81df-13b06418310e`)
//! - Stem mixing overflow/clipping protection and playback bus ducking/channel conservation

#![forbid(unsafe_code)]

use ef_audio_playback_bridge::mixer::MAX_MIX_DURATION_MS;
use ef_audio_playback_bridge::{
    AudioBusKind, AudioPlaybackError, CANONICAL_NARRATOR_FALLBACK_ID, CastManifestEntry,
    DEFAULT_DUCK_FLOOR_BPS, DistributionProfile, MAX_PLAYBACK_CHANNELS, MixerRenderConfig,
    PLAYBACK_GAIN_BPS_SCALE, PlaybackBusPoolState, PlaybackChannelBoundsError, WAV_HEADER_BYTES,
    WorldAlbum, apply_ducking_and_mute_pure, clamp_bus_gain_bps_pure,
    compute_bus_effective_gain_bps, encode_wav_pcm_s16le, enforce_voice_gate,
    equal_power_crossfade_gains, fnv1a_bytes, parse_and_verify_wav_header, render_boss_phase_mix,
    soft_knee_limit,
};

fn cloned_cast_entry(design_prompt: &str, fallback_voice_id: &str) -> CastManifestEntry {
    CastManifestEntry {
        id: "march_7th".to_owned(),
        canonical_name: "March 7th".to_owned(),
        voice_id: "cloned-march-7th-local-uuid".to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: design_prompt.to_owned(),
        fallback_voice_id: fallback_voice_id.to_owned(),
        fallback_voice_name: "Aha narrator".to_owned(),
        style: "bright and brisk".to_owned(),
        avatar_path: None,
    }
}

#[test]
fn wav_pcm_encoding_is_lossless_and_checks_bounds() {
    let samples = [i16::MIN, -32_767, -1, 0, 1, 32_767, i16::MAX, -16_384];
    let wav = encode_wav_pcm_s16le(&samples, 24_000, 2).expect("valid stereo wav");
    assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);

    let info = parse_and_verify_wav_header(&wav).expect("header must parse");
    assert_eq!(info.audio_format, 1);
    assert_eq!(info.channels, 2);
    assert_eq!(info.sample_rate_hz, 24_000);
    assert_eq!(info.bits_per_sample, 16);
    assert_eq!(info.block_align, 4);
    assert_eq!(info.byte_rate, 24_000 * 4);
    assert_eq!(info.data_bytes, (samples.len() * 2) as u32);

    for (idx, expected) in samples.into_iter().enumerate() {
        let start = WAV_HEADER_BYTES + idx * 2;
        let actual = i16::from_le_bytes([wav[start], wav[start + 1]]);
        assert_eq!(
            actual, expected,
            "sample {idx} did not round-trip losslessly"
        );
    }

    let empty = encode_wav_pcm_s16le(&[], 24_000, 1).expect("empty mono wav");
    assert_eq!(empty.len(), WAV_HEADER_BYTES);
    assert_eq!(
        parse_and_verify_wav_header(&empty)
            .expect("empty header parses")
            .data_bytes,
        0
    );

    assert!(matches!(
        encode_wav_pcm_s16le(&[0, 0], 0, 2),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
    assert!(matches!(
        encode_wav_pcm_s16le(&[0, 0], 24_000, 0),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
    assert!(matches!(
        encode_wav_pcm_s16le(&[0, 1, 2], 24_000, 2),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
    assert!(matches!(
        encode_wav_pcm_s16le(&[], 24_000, u16::MAX),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
    assert!(matches!(
        encode_wav_pcm_s16le(&[], u32::MAX, 2),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
}

#[test]
fn wav_header_parser_rejects_corrupt_and_truncated_buffers() {
    assert!(matches!(
        parse_and_verify_wav_header(&[0_u8; 0]),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
    assert!(matches!(
        parse_and_verify_wav_header(&[0_u8; WAV_HEADER_BYTES - 1]),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));

    let valid = encode_wav_pcm_s16le(&[0, 1, -1, 2], 24_000, 2).expect("valid wav");
    let mutations: &[(usize, u8)] = &[
        (0, b'X'),  // RIFF magic
        (4, 0xFF),  // riff_size mismatch
        (8, b'X'),  // WAVE magic
        (12, b'X'), // fmt magic
        (16, 18),   // fmt_size != 16
        (20, 3),    // IEEE float format tag != 1
        (36, b'X'), // data magic
        (40, 0xFE), // data_bytes mismatch
    ];

    for &(offset, value) in mutations {
        let mut bad = valid.clone();
        bad[offset] = value;
        assert!(
            matches!(
                parse_and_verify_wav_header(&bad),
                Err(AudioPlaybackError::InvalidWav { .. })
            ),
            "expected InvalidWav for mutation at byte offset {offset}"
        );
    }

    let mut truncated = valid.clone();
    truncated.pop();
    assert!(matches!(
        parse_and_verify_wav_header(&truncated),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));

    let mut zero_channels = valid.clone();
    zero_channels[22] = 0;
    zero_channels[23] = 0;
    assert!(matches!(
        parse_and_verify_wav_header(&zero_channels),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));

    let mut zero_sample_rate = valid;
    zero_sample_rate[24..28].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        parse_and_verify_wav_header(&zero_sample_rate),
        Err(AudioPlaybackError::InvalidWav { .. })
    ));
}

#[test]
fn limiter_and_crossfade_reject_non_finite_and_bound_peaks() {
    for non_finite in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(soft_knee_limit(non_finite), 0.0);
        let (g1, g2) = equal_power_crossfade_gains(non_finite);
        assert!(g1.is_finite() && g2.is_finite());
        assert!((g1 - 1.0).abs() < 1e-6);
        assert!(g2.abs() < 1e-6);
    }

    assert_eq!(soft_knee_limit(0.0), 0.0);
    assert_eq!(soft_knee_limit(0.5), 0.5);
    assert_eq!(soft_knee_limit(-0.75), -0.75);

    for extreme in [1.0_f32, 10.0, 100.0, 1.0e20, f32::MAX] {
        let pos = soft_knee_limit(extreme);
        let neg = soft_knee_limit(-extreme);
        assert!(pos.is_finite() && pos > 0.75 && pos <= 0.98);
        assert!(neg.is_finite() && (-0.98..-0.75).contains(&neg));
    }

    for step in -20..=20 {
        let t = step as f32 / 10.0;
        let (g1, g2) = equal_power_crossfade_gains(t);
        assert!(g1.is_finite() && g2.is_finite());
        assert!((0.0..=1.0).contains(&g1));
        assert!((0.0..=1.0).contains(&g2));
        let power = g1 * g1 + g2 * g2;
        assert!((power - 1.0).abs() < 1e-5, "power drift at t={t}: {power}");
    }
}

#[test]
fn mixer_config_validation_rejects_out_of_bounds_and_non_finite_params() {
    let base = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    assert_eq!(base.validate(), Ok(()));

    let mut bad_rate_low = base.clone();
    bad_rate_low.sample_rate_hz = 7_999;
    assert!(matches!(
        bad_rate_low.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut bad_rate_high = base.clone();
    bad_rate_high.sample_rate_hz = 96_001;
    assert!(matches!(
        bad_rate_high.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut zero_dur = base.clone();
    zero_dur.total_duration_ms = 0;
    assert!(matches!(
        zero_dur.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut too_long = base.clone();
    too_long.total_duration_ms = MAX_MIX_DURATION_MS + 1;
    assert!(matches!(
        too_long.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut bad_transition = base.clone();
    bad_transition.phase_transition_ms = bad_transition.total_duration_ms;
    assert!(matches!(
        bad_transition.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut zero_xfade = base.clone();
    zero_xfade.crossfade_duration_ms = 0;
    assert!(matches!(
        zero_xfade.validate(),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    for bad_duck in [0.1_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut cfg = base.clone();
        cfg.duck_attenuation_db = bad_duck;
        assert!(matches!(
            cfg.validate(),
            Err(AudioPlaybackError::InvalidMixerConfig { .. })
        ));
    }

    for bad_pan in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut cfg = base.clone();
        cfg.dialogue_windows[0].stereo_pan = bad_pan;
        assert!(matches!(
            cfg.validate(),
            Err(AudioPlaybackError::InvalidMixerConfig { .. })
        ));
    }

    for bad_freq in [-1.0_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut cfg = base.clone();
        cfg.dialogue_windows[0].fundamental_hz = bad_freq;
        assert!(matches!(
            cfg.validate(),
            Err(AudioPlaybackError::InvalidMixerConfig { .. })
        ));
    }
}

#[test]
fn boss_phase_mix_is_deterministic_clip_free_and_clamps_extreme_windows() {
    let mut cfg = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    cfg.total_duration_ms = 600;
    cfg.phase_transition_ms = 200;
    cfg.crossfade_duration_ms = 200;
    cfg.dialogue_windows[0].start_ms = 50;
    cfg.dialogue_windows[0].duration_ms = 150;
    cfg.dialogue_windows[1].start_ms = 250;
    cfg.dialogue_windows[1].duration_ms = 150;

    let mix_a = render_boss_phase_mix(&cfg).expect("render mix a");
    let mix_b = render_boss_phase_mix(&cfg).expect("render mix b");

    assert_eq!(mix_a.wav_bytes, mix_b.wav_bytes);
    assert_eq!(mix_a.wav_fnv1a_checksum, mix_b.wav_fnv1a_checksum);
    assert_eq!(mix_a.wav_fnv1a_checksum, fnv1a_bytes(&mix_a.wav_bytes));

    let hdr = parse_and_verify_wav_header(&mix_a.wav_bytes).expect("valid rendered wav");
    assert_eq!(hdr.sample_rate_hz, cfg.sample_rate_hz);
    assert_eq!(hdr.channels, 2);
    assert_eq!(hdr.data_bytes as usize, mix_a.pcm_i16.len() * 2);

    assert_eq!(mix_a.metrics.clipped_samples, 0);
    assert_eq!(mix_a.metrics.nan_or_inf_samples, 0);
    assert!(mix_a.metrics.peak_amplitude > 0.0 && mix_a.metrics.peak_amplitude <= 0.98);
    assert!(mix_a.metrics.crossfade_power_min >= 0.999);
    assert!(mix_a.metrics.crossfade_power_max <= 1.001);
    assert!(mix_a.metrics.ducking_gain_min < 0.6);
    assert!(mix_a.metrics.ducking_gain_max >= 0.99);

    for &s in &mix_a.pcm_f32 {
        assert!(s.is_finite() && (-1.0..=1.0).contains(&s));
    }

    // Extreme finite pan and duck attenuation must remain bounded without clipping or NaN.
    cfg.duck_attenuation_db = -96.0;
    cfg.dialogue_windows[0].stereo_pan = 100.0;
    cfg.dialogue_windows[1].stereo_pan = -100.0;
    let extreme = render_boss_phase_mix(&cfg).expect("extreme mix renders cleanly");
    assert_eq!(extreme.metrics.clipped_samples, 0);
    assert_eq!(extreme.metrics.nan_or_inf_samples, 0);
    assert!(extreme.metrics.peak_amplitude <= 0.98);
}

#[test]
fn commercial_voice_gate_enforces_canonical_narrator_fallback_uuid() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let valid_entry = cloned_cast_entry(
        "Bright, brisk young adult voice with playful cadence.",
        CANONICAL_NARRATOR_FALLBACK_ID,
    );
    let outcome = enforce_voice_gate(&[valid_entry], DistributionProfile::Commercial)
        .expect("valid fallback passes commercial gate");
    assert_eq!(outcome.fallback_count, 1);
    assert_eq!(outcome.resolutions.len(), 1);
    let resolved = &outcome.resolutions[0];
    assert_eq!(resolved.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(resolved.fallback_applied);
    assert!(resolved.offline_asset_path.is_none());

    let missing_prompt = cloned_cast_entry("   ", CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(matches!(
        enforce_voice_gate(&[missing_prompt], DistributionProfile::Commercial),
        Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            ..
        })
    ));

    let wrong_uuid = cloned_cast_entry(
        "Bright, brisk young adult voice.",
        "11111111-2222-3333-4444-555555555555",
    );
    assert!(matches!(
        enforce_voice_gate(&[wrong_uuid], DistributionProfile::Commercial),
        Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            ..
        })
    ));

    let empty_uuid = cloned_cast_entry("Bright, brisk young adult voice.", "");
    assert!(matches!(
        enforce_voice_gate(&[empty_uuid], DistributionProfile::Commercial),
        Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            ..
        })
    ));
}

#[test]
fn playback_bus_ducking_and_channel_pool_conserve_bounds() {
    assert_eq!(clamp_bus_gain_bps_pure(0), 0);
    assert_eq!(clamp_bus_gain_bps_pure(u16::MAX), PLAYBACK_GAIN_BPS_SCALE);

    // Mute strictly overrides base gain and floor.
    assert_eq!(
        apply_ducking_and_mute_pure(u16::MAX, 0, DEFAULT_DUCK_FLOOR_BPS, true),
        0
    );
    // Floor clamps attenuation.
    assert_eq!(
        apply_ducking_and_mute_pure(8_000, 9_500, DEFAULT_DUCK_FLOOR_BPS, false),
        DEFAULT_DUCK_FLOOR_BPS
    );
    // When base < floor, effective floor cannot amplify above base.
    assert_eq!(
        apply_ducking_and_mute_pure(1_000, 9_500, DEFAULT_DUCK_FLOOR_BPS, false),
        1_000
    );

    // Only Music and Ambience duck during dialogue.
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Music, 8_000, false, true, 5_000),
        4_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Ambience, 8_000, false, true, 5_000),
        4_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Dialogue, 8_000, false, true, 5_000),
        8_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Sfx, 8_000, false, true, 5_000),
        8_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Master, 8_000, false, true, 5_000),
        8_000
    );

    assert_eq!(
        PlaybackBusPoolState::new(0),
        Err(PlaybackChannelBoundsError::ZeroChannelCap)
    );
    assert_eq!(
        PlaybackBusPoolState::new(MAX_PLAYBACK_CHANNELS + 1),
        Err(PlaybackChannelBoundsError::ChannelCapTooLarge {
            cap: MAX_PLAYBACK_CHANNELS + 1,
            max: MAX_PLAYBACK_CHANNELS,
        })
    );

    let mut pool = PlaybackBusPoolState::new(4).expect("valid pool cap");
    assert_eq!(pool.acquire(3), (3, 0));
    assert!(pool.invariants_hold());
    assert_eq!(pool.acquire(5), (1, 4));
    assert_eq!(pool.active_channels, 4);
    assert!(pool.invariants_hold());
    assert_eq!(pool.release(10), 4);
    assert_eq!(pool.active_channels, 0);
    assert!(pool.invariants_hold());
}
