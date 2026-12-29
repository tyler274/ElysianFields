//! G147.16 E2E tests for `ef-audio-director`:
//! - Deterministic `343 m/s` thunder propagation delay & ducking envelope bounds
//! - 7-stem adaptive crossfade convergence across combat/stack/menu states
//! - Mixer finite gain clamping under `NaN`/`Inf`/`-1e30`/`1e30` inputs
//! - Fail-closed `Commercial` voice licensing gate & canonical narrator fallback

#![forbid(unsafe_code)]

use ef_audio_director::{
    AudioBus, CombatMusicDirector, DistributionProfile, DuckingRule, MAX_DUCK_DEPTH_BPS,
    MAX_GAIN_BPS, MAX_SOUND_SPEED_M_S, MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, MixerState,
    MusicCueEvent, MusicState, SOUNDSCAPE_STEM_COUNT, SoundscapeGameState, SpatialOutputMode,
    ThunderCueError, ThunderDuckEnvelope, VoiceSourceKind, WeatherStemAsset, WeatherStemKind,
    WeatherStemMixBps, WeatherStepInput, WorldAlbum, all_stem_gains_in_bounds, db_to_linear,
    route_weather_stem_for_profile, schedule_thunder_cue, step_stem_gains_bps,
    step_weather_audio_snapshot, target_stem_gains_bps, thunder_delay_ms,
    thunder_delay_ms_with_speed,
};

#[test]
fn thunder_propagation_delay_and_ducking_envelope_honor_343_ms_physics() {
    assert_eq!(thunder_delay_ms(0), 0);
    assert_eq!(thunder_delay_ms(343), 1_000);
    assert_eq!(thunder_delay_ms(686), 2_000);
    assert_eq!(thunder_delay_ms(85), 247);
    assert_eq!(
        thunder_delay_ms(u32::MAX),
        thunder_delay_ms(MAX_THUNDER_DISTANCE_M)
    );

    assert!(matches!(
        thunder_delay_ms_with_speed(343, 0),
        Err(ThunderCueError::SpeedOutOfBounds { speed_m_s: 0 })
    ));
    assert!(matches!(
        thunder_delay_ms_with_speed(343, MIN_SOUND_SPEED_M_S - 1),
        Err(ThunderCueError::SpeedOutOfBounds { .. })
    ));
    assert!(matches!(
        thunder_delay_ms_with_speed(343, MAX_SOUND_SPEED_M_S + 1),
        Err(ThunderCueError::SpeedOutOfBounds { .. })
    ));
    assert!(matches!(
        thunder_delay_ms_with_speed(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(ThunderCueError::DistanceExceedsCeiling { .. })
    ));

    let cue = schedule_thunder_cue(5_000, 686, 343).expect("valid thunder cue");
    assert_eq!(cue.delay_ms, 2_000);
    assert_eq!(cue.trigger_time_ms, 7_000);
    let sat = schedule_thunder_cue(u64::MAX - 10, 686, 343).expect("saturates cleanly");
    assert_eq!(sat.trigger_time_ms, u64::MAX);

    let input = WeatherStepInput {
        current_mix: WeatherStemMixBps {
            rain_bps: 12_000,
            wind_bps: 8_000,
            fog_bps: 2_000,
            thunder_bps: 0,
        },
        target_mix: WeatherStemMixBps {
            rain_bps: 9_000,
            wind_bps: 5_000,
            fog_bps: 4_000,
            thunder_bps: 15_000,
        },
        crossfade_step_bps: 2_500,
        base_music_gain_bps: 12_000,
        base_ambience_gain_bps: 8_000,
        elapsed_since_strike_ms: Some(1_100),
        strike_distance_m: 343,
        duck_env: ThunderDuckEnvelope {
            attack_ms: 80,
            hold_ms: 350,
            release_ms: 900,
            depth_bps: 9_999,
        },
        spatial_mode: SpatialOutputMode::HeadphonesBinauralHrtf,
    };
    let s1 = step_weather_audio_snapshot(&input);
    let s2 = step_weather_audio_snapshot(&input);
    assert_eq!(s1, s2);
    assert!(s1.stem_mix.all_in_bounds());
    assert!(s1.duck_attenuation_bps <= MAX_DUCK_DEPTH_BPS);
    assert!(s1.effective_music_gain_bps <= MAX_GAIN_BPS);
    assert!(s1.effective_ambience_gain_bps <= MAX_GAIN_BPS);
    assert!(s1.spatial_policy.hrtf_enabled);
}

#[test]
fn mixer_clamps_adversarial_floats_and_crossfades_stems_deterministically() {
    let mut mixer = MixerState::new();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
        assert!(mixer.set_bus_gain_db(AudioBus::Music, bad).is_err());
        assert_eq!(db_to_linear(bad), 0.0);
        let bad_rule = DuckingRule {
            trigger_bus: AudioBus::Voice,
            target_bus: AudioBus::Music,
            attenuation_db: bad,
            attack_ms: 10,
            hold_ms: 10,
            release_ms: 10,
        };
        assert!(bad_rule.validate().is_err());
    }

    // Combat -> BossPhaseTwoTransition always emits mandatory stinger before crossfade.
    let mut director =
        CombatMusicDirector::from_album(WorldAlbum::Pnc, MusicState::CombatEscalation);
    let events = director.transition_to(MusicState::BossPhaseTwoTransition, true);
    assert!(matches!(
        events.first(),
        Some(MusicCueEvent::FireStinger { .. })
    ));

    // 7-stem adaptive crossfade stays strictly inside [0, MAX_GAIN_BPS] and converges.
    let mut cur = [u16::MAX; SOUNDSCAPE_STEM_COUNT];
    for state in SoundscapeGameState::ALL {
        let tgt = target_stem_gains_bps(state);
        assert!(all_stem_gains_in_bounds(tgt));
        for _ in 0..10 {
            cur = step_stem_gains_bps(cur, tgt, 1_500);
            assert!(all_stem_gains_in_bounds(cur));
        }
        assert_eq!(cur, tgt);
    }

    // Commercial gate fails closed on wiki-cloned voice stems.
    let cloned = WeatherStemAsset {
        stem_id: "vo.clone".to_owned(),
        kind: WeatherStemKind::Rain,
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_narrator_uuid: None,
    };
    let route = route_weather_stem_for_profile(&cloned, DistributionProfile::Commercial);
    assert!(route.substituted_with_fallback);
    assert!(route.commercial_safe);
}
