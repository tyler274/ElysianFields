use ef_audio_director::{
    AssetGateDisposition, AudioAssetLicense, AudioBus, AudioDirectorError, AudioDirectorReport,
    CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, DistributionProfile, DuckingRule,
    EnvelopePhase, MixerState, MusicCueEvent, MusicState, VoiceSourceKind, VoiceboxLineCue,
    WorldAlbum, audit_commercial_audio_gate, db_to_linear, step_audio_director_showcase,
    voicebox_cues_to_licenses,
};
use std::collections::BTreeSet;

#[test]
fn world_album_keys_parse_all_five_and_reject_unknown() {
    let expected = ["hss", "jvi", "xlu", "pnc", "amp"];
    for (album, code) in WorldAlbum::ALL.into_iter().zip(expected) {
        assert_eq!(album.code(), code);
        assert_eq!(WorldAlbum::parse(code), Ok(album));
        assert_eq!(WorldAlbum::parse(&code.to_ascii_uppercase()), Ok(album));
    }
    let err = WorldAlbum::parse("xyz").unwrap_err();
    assert!(matches!(err, AudioDirectorError::UnknownWorldAlbum { .. }));
}

#[test]
fn music_states_cover_all_nine_with_unique_identifiers() {
    assert_eq!(MusicState::ALL.len(), 9);
    let ids: BTreeSet<&str> = MusicState::ALL
        .into_iter()
        .map(MusicState::as_str)
        .collect();
    assert_eq!(ids.len(), 9);
    assert!(MusicState::VictoryFanfare.is_terminal());
    assert!(MusicState::DefeatElegy.is_terminal());
    assert!(!MusicState::CombatEscalation.is_terminal());
    assert!(MusicState::BossPhaseOne.is_boss_state());
    assert!(MusicState::BossPhaseTwoTransition.is_boss_state());
    assert!(!MusicState::DuelCalm.is_boss_state());
}

#[test]
fn initial_start_track_matches_album_state_and_bpm() {
    let director = CombatMusicDirector::new("jvi", MusicState::DuelCalm).unwrap();
    assert_eq!(director.world_key(), "jvi");
    assert_eq!(director.bpm(), 124);
    assert_eq!(director.beats_per_bar(), 4);
    assert_eq!(
        director.start_initial(),
        MusicCueEvent::StartTrack {
            track_id: "ost.jvi.duel_calm".to_owned(),
            state: MusicState::DuelCalm,
            bpm: 124,
        }
    );
}

#[test]
fn beat_clock_advance_is_drift_free_across_chunk_sizes() {
    let mut single = CombatMusicDirector::from_album(WorldAlbum::Hss, MusicState::DuelCalm);
    let mut chunked = single.clone();

    single.advance_ms(2_500);
    for _ in 0..250 {
        chunked.advance_ms(10);
    }

    assert_eq!(single.elapsed_ms(), chunked.elapsed_ms());
    assert_eq!(single.bar_index(), chunked.bar_index());
    assert_eq!(
        single.bar_phase_millibeats(),
        chunked.bar_phase_millibeats()
    );
    assert_eq!(
        single.beats_until_next_bar(),
        chunked.beats_until_next_bar()
    );
}

#[test]
fn same_state_transition_holds_loop_without_counting_transition() {
    let mut director = CombatMusicDirector::from_album(WorldAlbum::Xlu, MusicState::DuelCalm);
    let events = director.transition_to(MusicState::DuelCalm, true);
    assert_eq!(events, vec![MusicCueEvent::HoldLoop]);
    assert_eq!(director.transition_count(), 0);
}

#[test]
fn beat_sync_aligns_crossfade_to_bar_while_unsynced_cuts_in_one_beat() {
    let mut synced = CombatMusicDirector::from_album(WorldAlbum::Hss, MusicState::DuelCalm);
    synced.set_bpm(120).unwrap(); // 1 beat = 500ms, 1 bar (4 beats) = 2000ms
    synced.advance_ms(500); // exact beat 1 => 3 beats until next bar downbeat
    assert_eq!(synced.beats_until_next_bar(), 3);
    assert!((synced.bar_phase_beats() - 1.0).abs() < 1e-4);

    let mut unsynced = synced.clone();
    let sync_events = synced.transition_to(MusicState::CombatEscalation, true);
    let unsync_events = unsynced.transition_to(MusicState::CombatEscalation, false);

    assert_eq!(
        sync_events[0],
        MusicCueEvent::BeatSyncedCrossfade {
            from: MusicState::DuelCalm,
            to: MusicState::CombatEscalation,
            beats: MusicState::CombatEscalation.default_crossfade_beats() + 3,
            bpm: 120,
        }
    );
    assert_eq!(
        unsync_events[0],
        MusicCueEvent::BeatSyncedCrossfade {
            from: MusicState::DuelCalm,
            to: MusicState::CombatEscalation,
            beats: 1,
            bpm: 120,
        }
    );
}

#[test]
fn boss_phase_two_always_fires_mandatory_stinger_and_crossfade() {
    for beat_sync in [false, true] {
        let mut director =
            CombatMusicDirector::from_album(WorldAlbum::Amp, MusicState::BossPhaseOne);
        let events = director.transition_to(MusicState::BossPhaseTwoTransition, beat_sync);
        assert_eq!(events.len(), 3);
        assert_eq!(
            events[0],
            MusicCueEvent::FireStinger {
                cue_id: "stinger.amp.boss_phase_two".to_owned(),
            }
        );
        assert!(matches!(
            events[1],
            MusicCueEvent::BeatSyncedCrossfade {
                from: MusicState::BossPhaseOne,
                to: MusicState::BossPhaseTwoTransition,
                ..
            }
        ));
        assert!(matches!(
            events[2],
            MusicCueEvent::StartTrack {
                state: MusicState::BossPhaseTwoTransition,
                ..
            }
        ));
    }
}

#[test]
fn boss_phase_edge_exports_pipeline_edge_with_stinger() {
    let director = CombatMusicDirector::from_album(WorldAlbum::Pnc, MusicState::BossPhaseOne);
    let edge = director.boss_phase_edge(
        MusicState::BossPhaseOne,
        MusicState::BossPhaseTwoTransition,
        2,
        4,
    );
    assert_eq!(edge.from_stem_id, "ost.pnc.boss_phase_one");
    assert_eq!(edge.to_stem_id, "ost.pnc.boss_phase_two_transition");
    assert_eq!(
        edge.stinger_stem_id.as_deref(),
        Some("stinger.pnc.boss_phase_two")
    );
    assert_eq!(edge.phase_index, 2);
    assert!(edge.crossfade_ms > 0);
}

#[test]
fn invalid_bpm_and_meter_are_rejected() {
    let mut director = CombatMusicDirector::from_album(WorldAlbum::Hss, MusicState::MatchSetup);
    assert_eq!(
        director.set_bpm(0),
        Err(AudioDirectorError::InvalidBpm { bpm: 0 })
    );
    assert_eq!(
        director.set_beats_per_bar(0),
        Err(AudioDirectorError::InvalidMeter { beats_per_bar: 0 })
    );
}

#[test]
fn voice_cue_ducks_music_by_exact_minus_6_db_with_full_envelope_recovery() {
    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::Voice, "vo.line.01", 300);

    // Mid-attack (20ms of 40ms) => -3.0 dB.
    mixer.step_ms(20);
    assert_eq!(mixer.envelopes()[0].phase(), EnvelopePhase::Attack);
    assert!((mixer.effective_music_gain_db() - (-3.0)).abs() < 1e-4);

    // Finish attack (40ms total) => exact -6.0 dB sustain.
    mixer.step_ms(20);
    assert_eq!(mixer.envelopes()[0].phase(), EnvelopePhase::Sustain);
    assert!((mixer.effective_music_gain_db() - (-6.0)).abs() < 1e-5);

    // Cue finishes at 300ms; halfway through 180ms hold => still -6.0 dB.
    mixer.step_ms(350);
    assert_eq!(mixer.active_cues_on(AudioBus::Voice), 0);
    assert_eq!(mixer.envelopes()[0].phase(), EnvelopePhase::Hold);
    assert!((mixer.effective_music_gain_db() - (-6.0)).abs() < 1e-5);

    // 90ms remaining in hold + 160ms of 320ms release => -3.0 dB.
    mixer.step_ms(250);
    assert_eq!(mixer.envelopes()[0].phase(), EnvelopePhase::Release);
    assert!((mixer.effective_music_gain_db() - (-3.0)).abs() < 1e-4);

    // Complete remaining 160ms of release => exact 0.0 dB idle.
    mixer.step_ms(160);
    assert_eq!(mixer.envelopes()[0].phase(), EnvelopePhase::Idle);
    assert!((mixer.effective_music_gain_db() - 0.0).abs() < 1e-5);
}

#[test]
fn mythic_etb_ducks_music_by_exact_minus_6_db_and_recovers() {
    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::SfxMythic, "sfx.mythic.etb", 200);
    mixer.step_ms(25);
    assert!((mixer.effective_music_gain_db() - (-6.0)).abs() < 1e-5);
    assert!((mixer.effective_music_gain_linear() - db_to_linear(-6.0)).abs() < 1e-5);

    mixer.step_ms(1_000);
    assert_eq!(mixer.total_active_cues(), 0);
    assert!((mixer.effective_music_gain_db() - 0.0).abs() < 1e-5);
}

#[test]
fn overlapping_voice_and_mythic_do_not_double_duck() {
    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::Voice, "vo.overlap", 200);
    mixer.trigger_cue(AudioBus::SfxMythic, "sfx.overlap", 600);
    mixer.step_ms(100);
    assert!((mixer.effective_music_gain_db() - (-6.0)).abs() < 1e-5);

    // After voice cue finishes + releases, mythic is still active so music stays at -6.0 dB.
    mixer.step_ms(450);
    assert_eq!(mixer.active_cues_on(AudioBus::Voice), 0);
    assert_eq!(mixer.active_cues_on(AudioBus::SfxMythic), 1);
    assert!((mixer.effective_music_gain_db() - (-6.0)).abs() < 1e-5);
}

#[test]
fn non_ducking_buses_do_not_attenuate_music() {
    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::SfxCombat, "sfx.hit", 300);
    mixer.trigger_cue(AudioBus::Ui, "ui.click", 100);
    mixer.step_ms(50);
    assert_eq!(mixer.active_cues_on(AudioBus::SfxCombat), 1);
    assert_eq!(mixer.active_cues_on(AudioBus::Ui), 1);
    assert!((mixer.effective_music_gain_db() - 0.0).abs() < 1e-5);
}

#[test]
fn large_step_matches_fine_grained_1ms_stepping() {
    let mut coarse = MixerState::new();
    let mut fine = MixerState::new();
    coarse.trigger_cue(AudioBus::Voice, "vo.det", 137);
    fine.trigger_cue(AudioBus::Voice, "vo.det", 137);

    coarse.step_ms(425);
    for _ in 0..425 {
        fine.step_ms(1);
    }

    assert_eq!(coarse.elapsed_ms(), fine.elapsed_ms());
    assert!((coarse.effective_music_gain_db() - fine.effective_music_gain_db()).abs() < 1e-4);
    assert_eq!(coarse.envelopes()[0].phase(), fine.envelopes()[0].phase());
}

#[test]
fn mixer_validation_and_cue_management_behave_safely() {
    let self_duck = DuckingRule {
        trigger_bus: AudioBus::Music,
        target_bus: AudioBus::Music,
        attenuation_db: -6.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(MixerState::with_rules(vec![self_duck]).is_err());

    let positive_duck = DuckingRule {
        trigger_bus: AudioBus::Voice,
        target_bus: AudioBus::Music,
        attenuation_db: 3.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(positive_duck.validate().is_err());

    let mut mixer = MixerState::new();
    assert!(mixer.set_bus_gain_db(AudioBus::Master, f32::NAN).is_err());
    mixer.trigger_cue(AudioBus::Voice, "vo.zero", 0);
    assert_eq!(mixer.total_active_cues(), 0);
    mixer.trigger_cue(AudioBus::Voice, "vo.a", 500);
    mixer.trigger_cue(AudioBus::Voice, "vo.b", 500);
    assert!(mixer.stop_cue("vo.a"));
    assert!(!mixer.stop_cue("vo.missing"));
    assert_eq!(mixer.active_cues_on(AudioBus::Voice), 1);
    mixer.clear_bus(AudioBus::Voice);
    assert_eq!(mixer.active_cues_on(AudioBus::Voice), 0);
}

#[test]
fn commercial_gate_fails_closed_on_missing_or_wrong_fallback() {
    let assets = vec![
        AudioAssetLicense {
            asset_id: "vo.missing_both".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: None,
            narrator_fallback_id: None,
        },
        AudioAssetLicense {
            asset_id: "vo.blank_prompt".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some("   ".to_owned()),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
        AudioAssetLicense {
            asset_id: "vo.wrong_fallback_id".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some("crisp mezzo voice".to_owned()),
            narrator_fallback_id: Some("00000000-0000-0000-0000-000000000000".to_owned()),
        },
    ];
    let report = audit_commercial_audio_gate(&assets, DistributionProfile::Commercial);
    assert!(!report.passed);
    assert_eq!(report.blocked_assets.len(), 3);
    assert_eq!(report.substituted_count, 0);
    assert!(
        report
            .decisions
            .iter()
            .all(|d| d.disposition == AssetGateDisposition::Blocked)
    );
}

#[test]
fn commercial_gate_resolves_cloned_voice_with_prompt_and_canonical_fallback() {
    let assets = vec![
        AudioAssetLicense {
            asset_id: "vo.clone.resolved".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some("dry deadpan alto, measured rhythm".to_owned()),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
        AudioAssetLicense {
            asset_id: "vo.narrator".to_owned(),
            source_kind: VoiceSourceKind::NarratorFallbackAha,
            non_commercial_only: false,
            fallback_design_prompt: None,
            narrator_fallback_id: None,
        },
    ];
    let report = audit_commercial_audio_gate(&assets, DistributionProfile::Commercial);
    assert!(report.passed);
    assert_eq!(report.substituted_count, 1);
    assert_eq!(report.allowed_count, 1);
    assert_eq!(
        report.decisions[0].disposition,
        AssetGateDisposition::SubstitutedWithFallback
    );
    assert_eq!(
        report.decisions[0].resolved_voice_id.as_deref(),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
}

#[test]
fn non_commercial_gate_allows_cloned_voices_with_attribution_and_voicebox_bridge() {
    let cues = vec![VoiceboxLineCue {
        card_id: "card_001".to_owned(),
        collector_number: "001".to_owned(),
        cue_filename: "vo_001.wav".to_owned(),
        sample_rate_hz: 24_000,
        frame_count: 6_000,
        cloned_voice: true,
        fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        bytes: 12_044,
    }];
    let licenses = voicebox_cues_to_licenses(&cues, Some("warm storyteller"), None);
    let nc_report = audit_commercial_audio_gate(&licenses, DistributionProfile::NonCommercial);
    assert!(nc_report.passed);
    assert_eq!(nc_report.attribution_required_count, 1);
    assert_eq!(
        nc_report.decisions[0].disposition,
        AssetGateDisposition::AllowedWithAttribution
    );
    assert!(nc_report.decisions[0].note.contains("attribution"));

    let c_report = audit_commercial_audio_gate(&licenses, DistributionProfile::Commercial);
    assert!(c_report.passed);
    assert_eq!(c_report.substituted_count, 1);
}

#[test]
fn empty_asset_id_fails_closed_under_both_profiles() {
    let assets = vec![AudioAssetLicense {
        asset_id: "  ".to_owned(),
        source_kind: VoiceSourceKind::OmniVoiceDesignPrompt,
        non_commercial_only: false,
        fallback_design_prompt: Some("clean prompt".to_owned()),
        narrator_fallback_id: None,
    }];
    assert!(!audit_commercial_audio_gate(&assets, DistributionProfile::Commercial).passed);
    assert!(!audit_commercial_audio_gate(&assets, DistributionProfile::NonCommercial).passed);
}

#[test]
fn showcase_report_exercises_all_systems_and_roundtrips_json() {
    let report = step_audio_director_showcase();
    assert_eq!(report.world_key, "pnc");
    assert_eq!(report.final_music_state, MusicState::VictoryFanfare);
    assert!(
        report
            .emitted_cue_events
            .iter()
            .any(|event| matches!(event, MusicCueEvent::FireStinger { cue_id } if cue_id == "stinger.pnc.boss_phase_two"))
    );
    assert!((report.ducked_music_gain_db - (-6.0)).abs() < 1e-5);
    assert!((report.recovered_music_gain_db - 0.0).abs() < 1e-5);
    assert!(!report.commercial_blocked_report.passed);
    assert!(report.commercial_resolved_report.passed);
    assert_eq!(report.commercial_resolved_report.substituted_count, 1);
    assert!(report.non_commercial_report.passed);
    assert_eq!(report.non_commercial_report.attribution_required_count, 1);

    let json = serde_json::to_string(&report).unwrap();
    let roundtrip: AudioDirectorReport = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, report);
}
