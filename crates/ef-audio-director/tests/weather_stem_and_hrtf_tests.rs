//! Integration tests for weather stem crossfades, thunder ducking, HRTF switch,
//! and fail-closed `Commercial` voice fallback routing.

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, MAX_DUCK_DEPTH_BPS, MAX_GAIN_BPS,
    SpatialOutputMode, ThunderDuckEnvelope, VoiceSourceKind, WeatherStemAsset, WeatherStemKind,
    WeatherStemMixBps, WeatherStepInput, apply_ducking_bps, compute_thunder_duck_bps,
    crossfade_stem_bps, crossfade_weather_mix, resolve_spatial_output_mode,
    route_weather_stem_for_profile, step_weather_audio_snapshot, thunder_delay_ms,
};

#[test]
fn weather_stem_crossfade_converges_and_clamps_bounds() {
    let start = WeatherStemMixBps {
        rain_bps: 1_000,
        wind_bps: 9_000,
        fog_bps: 15_000, // out of bounds on purpose
        thunder_bps: 0,
    };
    let target = WeatherStemMixBps {
        rain_bps: 8_000,
        wind_bps: 2_000,
        fog_bps: 4_000,
        thunder_bps: 12_000,
    };

    let mid = crossfade_weather_mix(start, target, 2_500);
    assert!(mid.all_in_bounds());
    assert_eq!(mid.rain_bps, 3_500);
    assert_eq!(mid.wind_bps, 6_500);
    assert_eq!(mid.fog_bps, 7_500);
    assert_eq!(mid.thunder_bps, 2_500);

    let done = crossfade_weather_mix(mid, target, u16::MAX);
    assert_eq!(done.rain_bps, 8_000);
    assert_eq!(done.wind_bps, 2_000);
    assert_eq!(done.fog_bps, 4_000);
    assert_eq!(done.thunder_bps, MAX_GAIN_BPS);
    assert_eq!(crossfade_stem_bps(u16::MAX, 500, 100), 9_900);
}

#[test]
fn thunder_ducking_respects_343_mps_delay_and_recovers_cleanly() {
    assert_eq!(thunder_delay_ms(0), 0);
    assert_eq!(thunder_delay_ms(343), 1_000);
    assert_eq!(thunder_delay_ms(1_029), 3_000);
    assert_eq!(thunder_delay_ms(999_999), (20_000 * 1_000) / 343);

    let env = ThunderDuckEnvelope {
        attack_ms: 100,
        hold_ms: 300,
        release_ms: 600,
        depth_bps: 10_000, // clamped to MAX_DUCK_DEPTH_BPS
    };

    // Before arrival (~1000ms at 343m): zero ducking.
    assert_eq!(compute_thunder_duck_bps(500, 343, env), 0);
    // Mid-attack (50ms after arrival): half of MAX_DUCK_DEPTH_BPS.
    assert_eq!(
        compute_thunder_duck_bps(1_050, 343, env),
        MAX_DUCK_DEPTH_BPS / 2
    );
    // Hold phase: exact capped depth.
    assert_eq!(
        compute_thunder_duck_bps(1_200, 343, env),
        MAX_DUCK_DEPTH_BPS
    );
    // Mid-release (300ms remaining of 600ms): half of MAX_DUCK_DEPTH_BPS.
    assert_eq!(
        compute_thunder_duck_bps(1_700, 343, env),
        MAX_DUCK_DEPTH_BPS / 2
    );
    // After release completes: full recovery to 0.
    assert_eq!(compute_thunder_duck_bps(2_500, 343, env), 0);

    assert_eq!(apply_ducking_bps(10_000, 5_000), 5_000);
    assert_eq!(apply_ducking_bps(8_000, 10_000), 0);
}

#[test]
fn hrtf_switch_and_commercial_gate_fail_closed_to_narrator() {
    let hrtf = resolve_spatial_output_mode(SpatialOutputMode::HeadphonesBinauralHrtf);
    let spk = resolve_spatial_output_mode(SpatialOutputMode::StereoSpeakers);
    assert!(hrtf.hrtf_enabled);
    assert!(!spk.hrtf_enabled);
    assert!(hrtf.crossfeed_bps > spk.crossfeed_bps);
    assert!(hrtf.stereo_width_bps > spk.stereo_width_bps);

    let clone = WeatherStemAsset {
        stem_id: "vo.wiki.sample.ogg".to_owned(),
        kind: WeatherStemKind::Thunder,
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_narrator_uuid: None,
    };
    let comm_route = route_weather_stem_for_profile(&clone, DistributionProfile::Commercial);
    assert!(comm_route.substituted_with_fallback);
    assert!(comm_route.commercial_safe);
    assert_eq!(comm_route.active_stem_id, CANONICAL_NARRATOR_FALLBACK_ID);

    let non_comm_route = route_weather_stem_for_profile(&clone, DistributionProfile::NonCommercial);
    assert!(!non_comm_route.substituted_with_fallback);
    assert!(!non_comm_route.commercial_safe);
    assert_eq!(non_comm_route.active_stem_id, "vo.wiki.sample.ogg");

    let clean = WeatherStemAsset {
        stem_id: "amb.rain.loop".to_owned(),
        kind: WeatherStemKind::Rain,
        source_kind: VoiceSourceKind::OmniVoiceDesignPrompt,
        non_commercial_only: false,
        fallback_narrator_uuid: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
    };
    let clean_comm = route_weather_stem_for_profile(&clean, DistributionProfile::Commercial);
    assert!(!clean_comm.substituted_with_fallback);
    assert!(clean_comm.commercial_safe);
    assert_eq!(clean_comm.active_stem_id, "amb.rain.loop");
}

#[test]
fn weather_audio_snapshot_is_deterministic_and_ducks_cleanly() {
    let cur = WeatherStemMixBps {
        rain_bps: 2_000,
        wind_bps: 1_000,
        fog_bps: 500,
        thunder_bps: 0,
    };
    let tgt = WeatherStemMixBps {
        rain_bps: 6_000,
        wind_bps: 3_000,
        fog_bps: 1_000,
        thunder_bps: 8_000,
    };
    let env = ThunderDuckEnvelope::default();

    let input = WeatherStepInput {
        current_mix: cur,
        target_mix: tgt,
        crossfade_step_bps: 1_500,
        base_music_gain_bps: 9_000,
        base_ambience_gain_bps: 8_000,
        elapsed_since_strike_ms: Some(1_150),
        strike_distance_m: 343,
        duck_env: env,
        spatial_mode: SpatialOutputMode::HeadphonesBinauralHrtf,
    };
    let s1 = step_weather_audio_snapshot(&input);
    let s2 = step_weather_audio_snapshot(&input);
    assert_eq!(s1, s2);
    assert_eq!(s1.thunder_delay_ms, 1_000);
    assert_eq!(s1.duck_attenuation_bps, 5_000);
    assert_eq!(s1.effective_music_gain_bps, 4_500);
    assert_eq!(s1.effective_ambience_gain_bps, 6_000);
    assert_eq!(s1.digest_hex.len(), 16);
}
