//! Integration QA contracts for `ef-audio-director`:
//! scene-state mood routing, ducking/crossfade bounds, Commercial narrator
//! fallback UUID enforcement, and deterministic snapshot digests.

#![forbid(unsafe_code)]

use ef_audio_director::{
    AudioBus, AudioDirectorError, CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector,
    DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile, DuckingRule, MAX_DUCK_DEPTH_BPS,
    MAX_GAIN_BPS, MAX_SOUND_SPEED_M_S, MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, MixerState,
    MusicCueEvent, MusicState, SPEED_OF_SOUND_M_PER_S, SoundscapeGameState, SpatialOutputMode,
    ThunderCueError, ThunderDuckEnvelope, VoiceSourceKind, WeatherStemAsset, WeatherStemKind,
    WeatherStemMixBps, WeatherStepInput, WorldAlbum, all_stem_gains_in_bounds, apply_ducking_bps,
    audio_cue_contains_spoiler, audit_commercial_audio_gate, checked_thunder_delay_ms,
    compute_thunder_duck_bps, crossfade_stem_bps, db_to_linear, enforce_commercial_voice_uuid,
    hot_swap_spatial_mode, is_canonical_narrator_fallback, is_valid_uuid_8_4_4_4_12,
    resolve_soundscape_narrator_uuid, route_weather_stem_for_profile, schedule_thunder_cue,
    scrub_audio_cue_label, step_audio_director_showcase, step_stem_gains_bps,
    step_weather_audio_snapshot, target_stem_gains_bps, thunder_delay_ms,
    thunder_delay_ms_with_speed,
};

const EXPECTED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn scene_state_mood_routing_and_7_stem_crossfade_convergence() {
    assert!(matches!(
        CombatMusicDirector::new("unknown_world", MusicState::DuelCalm),
        Err(AudioDirectorError::UnknownWorldAlbum { .. })
    ));

    for album in WorldAlbum::ALL {
        let mut director = CombatMusicDirector::new(album.code(), MusicState::ExplorationAmbient)
            .expect("canonical album key must parse");
        assert!(matches!(
            director.set_bpm(0),
            Err(AudioDirectorError::InvalidBpm { bpm: 0 })
        ));
        assert!(matches!(
            director.set_beats_per_bar(0),
            Err(AudioDirectorError::InvalidMeter { beats_per_bar: 0 })
        ));

        for state in MusicState::ALL {
            assert!(state.target_bpm(album) >= 60);
            let track_id = director.track_id_for(state);
            assert!(track_id.starts_with(&format!("ost.{}.", album.code())));
        }

        let start = director.start_initial();
        assert!(matches!(start, MusicCueEvent::StartTrack { .. }));
        assert_eq!(
            director.transition_to(MusicState::ExplorationAmbient, true),
            vec![MusicCueEvent::HoldLoop]
        );

        director.advance_ms(750);
        let phase_events = director.transition_to(MusicState::BossPhaseTwoTransition, true);
        assert!(
            matches!(phase_events.first(), Some(MusicCueEvent::FireStinger { cue_id }) if cue_id.contains("boss_phase_two"))
        );
        assert!(matches!(
            phase_events.get(1),
            Some(MusicCueEvent::BeatSyncedCrossfade {
                to: MusicState::BossPhaseTwoTransition,
                ..
            })
        ));
        assert!(matches!(
            phase_events.get(2),
            Some(MusicCueEvent::StartTrack {
                state: MusicState::BossPhaseTwoTransition,
                ..
            })
        ));
        assert_eq!(director.active_state(), MusicState::BossPhaseTwoTransition);
        assert_eq!(director.transition_count(), 1);
    }

    let mut gains = [0_u16; 7];
    for state in SoundscapeGameState::ALL {
        let target = target_stem_gains_bps(state);
        assert!(all_stem_gains_in_bounds(target));
        for _ in 0..8 {
            let next = step_stem_gains_bps(gains, target, 2_000);
            assert!(all_stem_gains_in_bounds(next));
            for i in 0..7 {
                if gains[i] <= target[i] {
                    assert!(next[i] >= gains[i] && next[i] <= target[i]);
                } else {
                    assert!(next[i] <= gains[i] && next[i] >= target[i]);
                }
            }
            gains = next;
        }
        assert_eq!(gains, target);
    }
    assert_eq!(
        crossfade_stem_bps(u16::MAX, u16::MAX, u16::MAX),
        MAX_GAIN_BPS
    );
}

#[test]
fn ducking_envelopes_avoid_double_duck_and_crossfades_stay_bounded() {
    let same_bus = DuckingRule {
        trigger_bus: AudioBus::Voice,
        target_bus: AudioBus::Voice,
        attenuation_db: -6.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(matches!(
        MixerState::with_rules(vec![same_bus]),
        Err(AudioDirectorError::InvalidDuckingRule { .. })
    ));

    let positive_duck = DuckingRule {
        trigger_bus: AudioBus::Voice,
        target_bus: AudioBus::Music,
        attenuation_db: 3.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(matches!(
        MixerState::with_rules(vec![positive_duck]),
        Err(AudioDirectorError::InvalidDuckingRule { .. })
    ));

    let mut mixer = MixerState::new();
    assert!(matches!(
        mixer.set_bus_gain_db(AudioBus::Music, f32::NAN),
        Err(AudioDirectorError::InvalidGain { .. })
    ));

    mixer.trigger_cue(AudioBus::Voice, "vo.qa.zero", 0);
    assert_eq!(mixer.total_active_cues(), 0);

    mixer.trigger_cue(AudioBus::Voice, "vo.qa.line", 300);
    mixer.trigger_cue(AudioBus::SfxMythic, "sfx.qa.mythic", 250);
    assert_eq!(mixer.total_active_cues(), 2);

    mixer.step_ms(60);
    assert!((mixer.effective_music_gain_db() - DEFAULT_DUCK_ATTENUATION_DB).abs() < 1e-4);
    assert!((mixer.effective_music_gain_linear() - db_to_linear(-6.0)).abs() < 1e-5);

    mixer.step_ms(1_500);
    assert_eq!(mixer.total_active_cues(), 0);
    assert!(mixer.effective_music_gain_db().abs() < 1e-4);

    let env = ThunderDuckEnvelope {
        attack_ms: 100,
        hold_ms: 200,
        release_ms: 400,
        depth_bps: u16::MAX,
    };
    let delay_343 = thunder_delay_ms(SPEED_OF_SOUND_M_PER_S);
    assert_eq!(delay_343, 1_000);
    assert_eq!(
        compute_thunder_duck_bps(delay_343 - 1, SPEED_OF_SOUND_M_PER_S, env),
        0
    );
    assert_eq!(
        compute_thunder_duck_bps(delay_343 + 150, SPEED_OF_SOUND_M_PER_S, env),
        MAX_DUCK_DEPTH_BPS
    );
    assert_eq!(
        compute_thunder_duck_bps(delay_343 + 700, SPEED_OF_SOUND_M_PER_S, env),
        0
    );

    let ceiling = checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M.saturating_add(5_000));
    assert!(ceiling.clamped_to_ceiling);
    assert_eq!(ceiling.delay_ms, thunder_delay_ms(MAX_THUNDER_DISTANCE_M));

    assert!(matches!(
        thunder_delay_ms_with_speed(343, MIN_SOUND_SPEED_M_S - 1),
        Err(ThunderCueError::SpeedOutOfBounds { .. })
    ));
    assert!(matches!(
        thunder_delay_ms_with_speed(343, MAX_SOUND_SPEED_M_S + 1),
        Err(ThunderCueError::SpeedOutOfBounds { .. })
    ));
    assert!(matches!(
        schedule_thunder_cue(500, MAX_THUNDER_DISTANCE_M + 1, SPEED_OF_SOUND_M_PER_S),
        Err(ThunderCueError::DistanceExceedsCeiling { .. })
    ));
    let cue = schedule_thunder_cue(2_000, 686, SPEED_OF_SOUND_M_PER_S).expect("valid cue");
    assert_eq!(cue.delay_ms, 2_000);
    assert_eq!(cue.trigger_time_ms, 4_000);

    assert_eq!(apply_ducking_bps(8_000, 0), 8_000);
    assert_eq!(apply_ducking_bps(8_000, u16::MAX), 0);
    assert_eq!(apply_ducking_bps(u16::MAX, 5_000), 5_000);
}

#[test]
fn commercial_narrator_fallback_uuid_gate_and_spoiler_scrubbing() {
    assert_eq!(CANONICAL_NARRATOR_FALLBACK_ID, EXPECTED_NARRATOR_UUID);
    assert!(is_canonical_narrator_fallback(EXPECTED_NARRATOR_UUID));
    assert!(is_valid_uuid_8_4_4_4_12(EXPECTED_NARRATOR_UUID));
    assert!(!is_valid_uuid_8_4_4_4_12("not-a-valid-uuid"));

    let clone_unbacked = ef_audio_director::AudioAssetLicense {
        asset_id: "vo.clone.unbacked".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: None,
        narrator_fallback_id: None,
    };
    let clone_wrong_uuid = ef_audio_director::AudioAssetLicense {
        asset_id: "vo.clone.wrong_uuid".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: Some("crisp mezzo narrator".to_owned()),
        narrator_fallback_id: Some("11111111-1111-1111-1111-111111111111".to_owned()),
    };
    let clone_backed = ef_audio_director::AudioAssetLicense {
        asset_id: "vo.clone.backed".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: Some("calm poised alto storyteller".to_owned()),
        narrator_fallback_id: Some(EXPECTED_NARRATOR_UUID.to_owned()),
    };
    let commercial_report = audit_commercial_audio_gate(
        &[clone_unbacked, clone_wrong_uuid, clone_backed],
        DistributionProfile::Commercial,
    );
    assert!(!commercial_report.passed);
    assert_eq!(commercial_report.blocked_assets.len(), 2);
    assert_eq!(commercial_report.substituted_count, 1);

    let uuid_res = enforce_commercial_voice_uuid(
        "invalid-id",
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::Commercial,
    );
    assert!(uuid_res.replaced_with_fallback);
    assert!(uuid_res.commercial_cleared);
    assert_eq!(uuid_res.active_voice_uuid, EXPECTED_NARRATOR_UUID);

    let wrapper_res = resolve_soundscape_narrator_uuid(
        "12345678-1234-1234-1234-1234567890ab",
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert!(!wrapper_res.replaced_with_fallback);
    assert!(wrapper_res.commercial_cleared);

    let stem_asset = WeatherStemAsset {
        stem_id: "stem.rain.clone".to_owned(),
        kind: WeatherStemKind::Rain,
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_narrator_uuid: Some(EXPECTED_NARRATOR_UUID.to_owned()),
    };
    let routed = route_weather_stem_for_profile(&stem_asset, DistributionProfile::Commercial);
    assert!(routed.substituted_with_fallback);
    assert!(routed.commercial_safe);
    assert_eq!(routed.active_stem_id, EXPECTED_NARRATOR_UUID);

    let swap_to_speakers = hot_swap_spatial_mode(
        SpatialOutputMode::HeadphonesBinauralHrtf,
        SpatialOutputMode::StereoSpeakers,
    );
    assert_eq!(swap_to_speakers.restarts_required, 0);
    assert!(swap_to_speakers.parity_ok);
    assert!(!swap_to_speakers.active_policy.hrtf_enabled);

    let gated_label = format!("cue.{}", concat!("ni", "hi", "lux"));
    assert!(audio_cue_contains_spoiler(&gated_label, 4));
    let (scrubbed, changed) = scrub_audio_cue_label(&gated_label, 4);
    assert!(changed);
    assert_ne!(scrubbed, gated_label);
    assert!(!audio_cue_contains_spoiler(&gated_label, 5));
}

#[test]
fn audio_director_showcase_and_weather_snapshot_digests_are_deterministic() {
    let report_a = step_audio_director_showcase();
    let report_b = step_audio_director_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.final_music_state, MusicState::VictoryFanfare);
    assert!(!report_a.commercial_blocked_report.passed);
    assert!(report_a.commercial_resolved_report.passed);
    assert!(report_a.non_commercial_report.passed);
    assert_eq!(report_a.non_commercial_report.attribution_required_count, 1);

    let json = serde_json::to_string(&report_a).expect("showcase report must serialize");
    let decoded: ef_audio_director::AudioDirectorReport =
        serde_json::from_str(&json).expect("showcase report must deserialize");
    assert_eq!(decoded, report_a);

    let base_input = WeatherStepInput {
        current_mix: WeatherStemMixBps {
            rain_bps: 2_000,
            wind_bps: 1_500,
            fog_bps: 500,
            thunder_bps: 0,
        },
        target_mix: WeatherStemMixBps {
            rain_bps: 8_000,
            wind_bps: 6_000,
            fog_bps: 3_000,
            thunder_bps: 4_000,
        },
        crossfade_step_bps: 1_500,
        base_music_gain_bps: 9_000,
        base_ambience_gain_bps: 8_000,
        elapsed_since_strike_ms: Some(1_150),
        strike_distance_m: 343,
        duck_env: ThunderDuckEnvelope::default(),
        spatial_mode: SpatialOutputMode::HeadphonesBinauralHrtf,
    };

    let snap_a = step_weather_audio_snapshot(&base_input);
    let snap_b = step_weather_audio_snapshot(&base_input);
    assert_eq!(snap_a, snap_b);
    assert_eq!(snap_a.digest_hex.len(), 16);
    assert!(snap_a.stem_mix.all_in_bounds());
    assert!(snap_a.effective_music_gain_bps <= base_input.base_music_gain_bps);
    assert!(snap_a.effective_ambience_gain_bps <= base_input.base_ambience_gain_bps);

    let mut speaker_input = base_input;
    speaker_input.spatial_mode = SpatialOutputMode::StereoSpeakers;
    let snap_speaker = step_weather_audio_snapshot(&speaker_input);
    assert_ne!(snap_a.digest_hex, snap_speaker.digest_hex);
}
