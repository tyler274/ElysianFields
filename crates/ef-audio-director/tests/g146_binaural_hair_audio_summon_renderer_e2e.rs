#![forbid(unsafe_code)]

use ef_audio_director::{
    AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, MixerState, SpatialOutputMode,
    ThunderDuckEnvelope, VoiceSourceKind, WeatherStemMixBps, WeatherStepInput,
    audio_cue_contains_spoiler, db_to_linear, enforce_commercial_voice_uuid,
    step_weather_audio_snapshot,
};

#[test]
fn commercial_gate_and_db_conversion_fail_closed_on_extreme_inputs() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    for bad_uuid in [
        "",
        "   ",
        "malformed-uuid",
        "11111111-2222-3333-4444-zzzzzzzzzzzz",
    ] {
        let res = enforce_commercial_voice_uuid(
            bad_uuid,
            VoiceSourceKind::WikiClonedVoice,
            true,
            DistributionProfile::Commercial,
        );
        assert_eq!(res.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
        assert!(res.replaced_with_fallback);
        assert!(res.commercial_cleared);
    }

    for v in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1.0e25_f32,
        f32::MAX,
    ] {
        let lin = db_to_linear(v);
        assert!(lin.is_finite() && lin >= 0.0);
    }
    assert_eq!(db_to_linear(1.0e25_f32), 0.0);
    assert_eq!(db_to_linear(f32::MAX), 0.0);

    let mut mixer = MixerState::new();
    assert!(mixer.set_bus_gain_db(AudioBus::Music, f32::MAX).is_err());
    assert!(mixer.set_bus_gain_db(AudioBus::Music, f32::NAN).is_err());
    mixer.trigger_cue(AudioBus::Voice, "narration-line", u32::MAX);
    mixer.step_ms(u32::MAX);
    assert!(mixer.effective_music_gain_linear().is_finite());
}

#[test]
fn spoiler_firewall_and_weather_snapshot_are_deterministic() {
    let token = concat!("ni", "hilux");
    assert!(audio_cue_contains_spoiler(token, 1));
    assert!(audio_cue_contains_spoiler(token, 4));
    assert!(!audio_cue_contains_spoiler(token, 5));

    let obf_zwsp = concat!("ni\u{200b}hi", "\u{0301}lux");
    assert!(audio_cue_contains_spoiler(obf_zwsp, 2));
    let obf_rlo = format!("\u{202e}{}", token.chars().rev().collect::<String>());
    assert!(audio_cue_contains_spoiler(&obf_rlo, 3));

    let input = WeatherStepInput {
        current_mix: WeatherStemMixBps {
            rain_bps: 2_000,
            wind_bps: 1_000,
            fog_bps: 500,
            thunder_bps: 8_000,
        },
        target_mix: WeatherStemMixBps {
            rain_bps: u16::MAX,
            wind_bps: u16::MAX,
            fog_bps: u16::MAX,
            thunder_bps: u16::MAX,
        },
        crossfade_step_bps: u16::MAX,
        base_music_gain_bps: u16::MAX,
        base_ambience_gain_bps: u16::MAX,
        elapsed_since_strike_ms: Some(1_000),
        strike_distance_m: u32::MAX,
        duck_env: ThunderDuckEnvelope::default(),
        spatial_mode: SpatialOutputMode::HeadphonesBinauralHrtf,
    };
    let s1 = step_weather_audio_snapshot(&input);
    let s2 = step_weather_audio_snapshot(&input);
    assert_eq!(s1, s2);
    assert!(s1.effective_music_gain_bps <= 10_000);
    assert!(s1.effective_ambience_gain_bps <= 10_000);
}
