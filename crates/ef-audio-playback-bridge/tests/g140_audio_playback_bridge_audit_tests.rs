#![forbid(unsafe_code)]
//! Regression tests for `ef-audio-playback-bridge` mixer duration/OOM caps,
//! non-finite cue guards, WAV integer overflow checks, and Commercial narrator fallback.

use ef_audio_playback_bridge::mixer::MAX_MIX_DURATION_MS;
use ef_audio_playback_bridge::{
    AudioPlaybackError, CANONICAL_NARRATOR_FALLBACK_ID, DialogueCueWindow, DistributionProfile,
    DynamicIntensityTier, MixerRenderConfig, PlanetarySoundtrackProfile, WorldAlbum,
    encode_wav_pcm_s16le, equal_power_crossfade_gains, is_aha_narrator_hook_valid,
    render_boss_phase_mix, resolve_aha_narrator_cue,
};

#[test]
fn mixer_rejects_excess_duration_and_non_finite_dialogue_windows() {
    let mut cfg = MixerRenderConfig::showcase_default(WorldAlbum::Jvi);
    cfg.total_duration_ms = MAX_MIX_DURATION_MS + 1;
    assert!(matches!(
        render_boss_phase_mix(&cfg),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut bad_pan = MixerRenderConfig::showcase_default(WorldAlbum::Jvi);
    bad_pan.dialogue_windows = vec![DialogueCueWindow {
        cue_id: "nan-pan".to_owned(),
        speaker: "narrator".to_owned(),
        start_ms: 0,
        duration_ms: 100,
        stereo_pan: f32::NAN,
        fundamental_hz: 220.0,
    }];
    assert!(matches!(
        render_boss_phase_mix(&bad_pan),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));

    let mut bad_hz = MixerRenderConfig::showcase_default(WorldAlbum::Jvi);
    bad_hz.dialogue_windows = vec![DialogueCueWindow {
        cue_id: "inf-hz".to_owned(),
        speaker: "narrator".to_owned(),
        start_ms: 0,
        duration_ms: 100,
        stereo_pan: 0.0,
        fundamental_hz: f32::INFINITY,
    }];
    assert!(matches!(
        render_boss_phase_mix(&bad_hz),
        Err(AudioPlaybackError::InvalidMixerConfig { .. })
    ));
}

#[test]
fn wav_encoder_rejects_channel_and_byte_rate_overflow() {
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
fn crossfade_and_commercial_narrator_fallback_are_safe() {
    let (l_nan, r_nan) = equal_power_crossfade_gains(f32::NAN);
    assert!(l_nan.is_finite() && r_nan.is_finite());
    assert!((l_nan - 1.0).abs() < 1e-6);
    assert!(r_nan.abs() < 1e-6);

    let hook = resolve_aha_narrator_cue(
        PlanetarySoundtrackProfile::BelobogEternalFreeze,
        DynamicIntensityTier::BossPhase2,
        DistributionProfile::Commercial,
        Some("local-clone-voice-id"),
    )
    .expect("commercial fallback must succeed");
    assert!(hook.fallback_applied);
    assert_eq!(hook.voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(is_aha_narrator_hook_valid(
        &hook,
        DistributionProfile::Commercial
    ));
}
