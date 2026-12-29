#![forbid(unsafe_code)]
//! G144.6 QA suite for `ef-audio-playback-bridge`: equal-power crossfade gain
//! conservation without negative overshoot, WAV zero-rate/channel/size rejection,
//! and bounded playback bus ducking / mute override / channel pool conservation.

use ef_audio_playback_bridge::{
    AudioBusKind, DEFAULT_DUCK_FLOOR_BPS, MAX_PLAYBACK_CHANNELS, PLAYBACK_GAIN_BPS_SCALE,
    PlaybackBusPoolState, PlaybackChannelBoundsError, apply_ducking_and_mute_pure,
    compute_bus_effective_gain_bps, encode_wav_pcm_s16le, equal_power_crossfade_gains,
    parse_and_verify_wav_header,
};

#[test]
fn equal_power_crossfade_conserves_power_without_negative_overshoot() {
    for i in 0..=1_000 {
        let t = i as f32 / 1_000.0;
        let (g1, g2) = equal_power_crossfade_gains(t);
        assert!((0.0..=1.0).contains(&g1), "g1 out of [0,1] at t={t}: {g1}");
        assert!((0.0..=1.0).contains(&g2), "g2 out of [0,1] at t={t}: {g2}");
        let power = g1 * g1 + g2 * g2;
        assert!(
            (power - 1.0).abs() < 1e-5,
            "power mismatch at t={t}: {power}"
        );
    }

    let (end_g1, end_g2) = equal_power_crossfade_gains(1.0);
    assert_eq!(end_g1, 0.0);
    assert_eq!(end_g2, 1.0);

    for extreme in [-10.0_f32, 10.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (g1, g2) = equal_power_crossfade_gains(extreme);
        assert!(g1.is_finite() && g2.is_finite());
        assert!((0.0..=1.0).contains(&g1));
        assert!((0.0..=1.0).contains(&g2));
    }
}

#[test]
fn wav_header_validator_rejects_zero_rate_zero_channels_and_size_mismatches() {
    let samples = vec![0i16, 1000, -1000, 500];
    let wav = encode_wav_pcm_s16le(&samples, 24_000, 2).expect("valid stereo wav");
    let info = parse_and_verify_wav_header(&wav).expect("header verifies");
    assert_eq!(info.channels, 2);
    assert_eq!(info.sample_rate_hz, 24_000);
    assert_eq!(info.data_bytes, (samples.len() * 2) as u32);

    // Zero channels rejected.
    let mut zero_ch = wav.clone();
    zero_ch[22..24].copy_from_slice(&0u16.to_le_bytes());
    assert!(parse_and_verify_wav_header(&zero_ch).is_err());

    // Zero sample rate rejected.
    let mut zero_sr = wav.clone();
    zero_sr[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert!(parse_and_verify_wav_header(&zero_sr).is_err());

    // Non-PCM format tag rejected.
    let mut bad_fmt = wav.clone();
    bad_fmt[20..22].copy_from_slice(&3u16.to_le_bytes());
    assert!(parse_and_verify_wav_header(&bad_fmt).is_err());

    // RIFF size mismatch rejected.
    let mut bad_riff = wav.clone();
    bad_riff[4..8].copy_from_slice(&12u32.to_le_bytes());
    assert!(parse_and_verify_wav_header(&bad_riff).is_err());

    // Truncated buffer and bad magic rejected.
    assert!(parse_and_verify_wav_header(&wav[..20]).is_err());
    let mut bad_magic = wav;
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert!(parse_and_verify_wav_header(&bad_magic).is_err());
}

#[test]
fn playback_bus_ducking_mute_override_and_pool_conservation_hold() {
    assert_eq!(
        apply_ducking_and_mute_pure(8_000, 5_000, DEFAULT_DUCK_FLOOR_BPS, true),
        0
    );
    assert_eq!(
        apply_ducking_and_mute_pure(u16::MAX, 5_000, DEFAULT_DUCK_FLOOR_BPS, false),
        5_000
    );
    assert_eq!(
        apply_ducking_and_mute_pure(1_000, 9_999, 5_000, false),
        1_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Dialogue, 8_000, false, true, 5_000),
        8_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Music, 8_000, false, true, 5_000),
        4_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Ambience, 8_000, true, true, 5_000),
        0
    );
    assert!(
        compute_bus_effective_gain_bps(AudioBusKind::Sfx, u16::MAX, false, false, 0)
            <= PLAYBACK_GAIN_BPS_SCALE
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

    let mut pool = PlaybackBusPoolState::new(4).expect("pool of 4");
    assert_eq!(pool.acquire(3), (3, 0));
    assert_eq!(pool.acquire(3), (1, 2));
    assert_eq!(pool.release(10), 4);
    assert!(pool.invariants_hold());
    assert_eq!(pool.active_channels, 0);
}
