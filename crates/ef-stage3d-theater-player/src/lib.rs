#![forbid(unsafe_code)]
//! Synchronized Stage3D act playback timeline bridging audio, voice, VFX, and Spoiler Firewall.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod destination_cues;
pub mod player;
#[cfg(feature = "bevy-plugin")]
pub mod pmx_stage_actor;
pub mod timeline;
pub mod weather_lighting_and_act_sync;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    LoadTheaterActMessage, SelectTheaterActMessage, SetTheaterPlayingMessage,
    SetTheaterSpeedMessage, Stage3dTheaterBevyPlugin, Stage3dTheaterConfig, Stage3dTheaterResource,
    Stage3dTheaterSystemSet, TheaterActorGltfDriver, TheaterCueFrameEmittedMessage,
    default_theater_gltf_scene_label,
};
#[cfg(feature = "bevy-plugin")]
pub use pmx_stage_actor::{
    STAGE3D_NARRATOR_FALLBACK_UUID, STAGE3D_PHYSICS_FIXED_DT, STAGE3D_PHYSICS_FIXED_HZ,
    Stage3dAbyssalShaderDescriptor, Stage3dActorRole, Stage3dActorTelemetry,
    Stage3dHosieryShaderDescriptor, Stage3dPhysicsShowcaseConfig, Stage3dPhysicsShowcasePlugin,
    Stage3dPhysicsSystemSet, Stage3dPmxActorBinding, Stage3dPmxError, Stage3dShowcaseCastMember,
    Stage3dShowcaseTelemetrySummary, WetExposureMode, resolve_character_preset,
    spawn_stage3d_showcase_cast, validated_character_presets,
};

pub use destination_cues::{
    StageAhaNarratorCue, StageDestinationCueFrame, StageIntensityLayer, StagePlanetaryDestination,
    build_destination_cue_plan, compile_act_with_destination_cues, destination_cues_digest,
    is_stage_text_spoiler_safe_ascii, map_theater_frame_to_destination_cue,
};
pub use ef_audio_director::{MusicCueEvent, MusicState, WorldAlbum};
pub use ef_stage3d_core::{DistributionProfile, Stage3dAct};
pub use player::{
    CompiledActTimeline, Stage3dTheaterPlayer, Stage3dTheaterReport, run_stage3d_theater_showcase,
};
pub use timeline::{
    CameraShotKind, FNV1A_OFFSET_BASIS, FNV1A_PRIME, PlaybackSpeedMode, TheaterCueFrame,
    TheaterPlayerError, VisemeHint, compute_frames_digest, format_act_id, validate_cue_timeline,
    volume_book_ordinal,
};
pub use weather_lighting_and_act_sync::{
    MAIN_BOOK_ACT_COUNT, NOVELLA_ACT_COUNT, REDUCED_MOTION_MAX_FLASH_BPS, STAGE_MAX_BPS,
    STAGE_MAX_THUNDER_DISTANCE_M, STAGE_SPOILER_MARKER, STAGE_THUNDER_SPEED_M_PER_S,
    StageActSyncCue, StageRgb8, StageWeatherActSyncBundle, StageWeatherLightingCue,
    StageWeatherMode, StageWorkKind, build_stage_weather_act_bundle, build_stage_weather_lighting,
    clamp_stage_flash_bps, is_valid_act_number, required_act_count, schedule_stage_act_sync,
    scrub_stage_caption_ascii, stage_caption_has_spoiler, stage_thunder_delay_ms,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB};
    use ef_stage3d_core::{
        BeatEntry, BeatKind, CameraShot, CastEntry, Mood, Pace, STAGE3D_SCHEMA_VERSION, SceneEntry,
        SoundCueType, SoundEvent, StageZone, VocalFx, VoiceBaseline,
    };
    use ef_voice_cast_bridge::{
        OfflineVoiceManifest, PronunciationLexicon, VoiceProfileRef, VoiceResolutionMode,
    };

    use super::*;

    fn sample_act(volume_id: &str, act_number: u32) -> Stage3dAct {
        let mut smile = BTreeMap::new();
        smile.insert("mouthSmileLeft".to_owned(), 0.8);
        smile.insert("mouthSmileRight".to_owned(), 0.8);
        smile.insert("jawOpen".to_owned(), 0.5);

        let cast = vec![
            CastEntry {
                id: "narrator".to_owned(),
                voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                voicebox_zip: Some("local_mirror/voices/aha_narrator.voicebox.zip".to_owned()),
                avatar_path: None,
                baseline: VoiceBaseline::Measured,
                style: "wry".to_owned(),
                non_commercial_only: false,
                default_stage_zone: StageZone::OffstageNarrator,
            },
            CastEntry {
                id: "stelle".to_owned(),
                voice_id: "vb-stelle-en-01".to_owned(),
                voicebox_zip: Some("local_mirror/voices/stelle.voicebox.zip".to_owned()),
                avatar_path: None,
                baseline: VoiceBaseline::Low,
                style: "deadpan".to_owned(),
                non_commercial_only: true,
                default_stage_zone: StageZone::Center,
            },
            CastEntry {
                id: "dan_heng".to_owned(),
                voice_id: "vb-dan-heng-en-01".to_owned(),
                voicebox_zip: Some("local_mirror/voices/dan_heng.voicebox.zip".to_owned()),
                avatar_path: None,
                baseline: VoiceBaseline::Measured,
                style: "measured".to_owned(),
                non_commercial_only: true,
                default_stage_zone: StageZone::StageLeft,
            },
        ];

        let scenes = vec![SceneEntry {
            scene_id: "sc-01".to_owned(),
            chapter_id: "ch-01".to_owned(),
            title: "Station Concourse".to_owned(),
            pov: "stelle".to_owned(),
            location: "Observation Deck".to_owned(),
            lighting_mood: "cool_slate".to_owned(),
            participants: vec![
                "narrator".to_owned(),
                "stelle".to_owned(),
                "dan_heng".to_owned(),
            ],
        }];

        let beats = vec![
            BeatEntry {
                audio_cue_id: "b-01".to_owned(),
                chapter_id: "ch-01".to_owned(),
                scene_id: "sc-01".to_owned(),
                speaker: "narrator".to_owned(),
                is_frame_narrator: true,
                kind: BeatKind::Narration,
                stage_zone: StageZone::OffstageNarrator,
                stereo_pan: 0.0,
                camera_shot: CameraShot::WideEstablish,
                lighting_mood: "cool_slate".to_owned(),
                mood: Mood::Neutral,
                intensity: 1,
                pace: Pace::Normal,
                pause_ms: 200,
                nv_tags: Vec::new(),
                facial_expression: "calm".to_owned(),
                blendshape_hint: BTreeMap::new(),
                vocal_fx: VocalFx::AeonResonance,
                text: "Glass windows held back the silent dark.".to_owned(),
                omnivoice_performance_text: None,
                qwen_performance_text: None,
                qwen_instruct: None,
            },
            BeatEntry {
                audio_cue_id: "b-02".to_owned(),
                chapter_id: "ch-01".to_owned(),
                scene_id: "sc-01".to_owned(),
                speaker: "stelle".to_owned(),
                is_frame_narrator: false,
                kind: BeatKind::Dialogue,
                stage_zone: StageZone::Center,
                stereo_pan: 0.0,
                camera_shot: CameraShot::MediumTwoShot,
                lighting_mood: "cool_slate".to_owned(),
                mood: Mood::Joy,
                intensity: 1,
                pace: Pace::Normal,
                pause_ms: 150,
                nv_tags: vec!["[laugh]".to_owned()],
                facial_expression: "amused".to_owned(),
                blendshape_hint: smile,
                vocal_fx: VocalFx::None,
                text: "[sigh] Did someone leave the kettle humming?".to_owned(),
                omnivoice_performance_text: None,
                qwen_performance_text: None,
                qwen_instruct: None,
            },
            BeatEntry {
                audio_cue_id: "b-03".to_owned(),
                chapter_id: "ch-01".to_owned(),
                scene_id: "sc-01".to_owned(),
                speaker: "dan_heng".to_owned(),
                is_frame_narrator: false,
                kind: BeatKind::Dialogue,
                stage_zone: StageZone::StageLeft,
                stereo_pan: -0.3,
                camera_shot: CameraShot::CloseupDialogue,
                lighting_mood: "amber_alert".to_owned(),
                mood: Mood::Suspicion,
                intensity: 2,
                pace: Pace::Fast,
                pause_ms: 100,
                nv_tags: Vec::new(),
                facial_expression: "focused".to_owned(),
                blendshape_hint: BTreeMap::new(),
                vocal_fx: VocalFx::None,
                text: "Not the kettle. Hull resonance is spiking.".to_owned(),
                omnivoice_performance_text: None,
                qwen_performance_text: None,
                qwen_instruct: None,
            },
            BeatEntry {
                audio_cue_id: "b-04".to_owned(),
                chapter_id: "ch-01".to_owned(),
                scene_id: "sc-01".to_owned(),
                speaker: "narrator".to_owned(),
                is_frame_narrator: true,
                kind: BeatKind::Narration,
                stage_zone: StageZone::OffstageNarrator,
                stereo_pan: 0.0,
                camera_shot: CameraShot::NarratorOverlook,
                lighting_mood: "cool_slate".to_owned(),
                mood: Mood::Relief,
                intensity: 0,
                pace: Pace::Slow,
                pause_ms: 0,
                nv_tags: Vec::new(),
                facial_expression: "calm".to_owned(),
                blendshape_hint: BTreeMap::new(),
                vocal_fx: VocalFx::AeonResonance,
                text: "Quiet settled once the bulkhead locked.".to_owned(),
                omnivoice_performance_text: None,
                qwen_performance_text: None,
                qwen_instruct: None,
            },
        ];

        let sound_events = vec![SoundEvent {
            audio_cue_id: Some("b-03".to_owned()),
            chapter_id: Some("ch-01".to_owned()),
            scene_id: Some("sc-01".to_owned()),
            cue_type: SoundCueType::BossPhase,
            track_id: Some("ost.hss.boss_phase_two_transition".to_owned()),
            phase: Some(2),
            detail: Some("Alert klaxon".to_owned()),
        }];

        Stage3dAct {
            schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
            volume_id: volume_id.to_owned(),
            book_title: "Station Prelude".to_owned(),
            act_number,
            act_title: "Act One: Observation Deck".to_owned(),
            narrator_persona: "aeon_frame_narrator".to_owned(),
            narrator_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            distribution_profile: DistributionProfile::NonCommercial,
            cast,
            scenes,
            beats,
            sound_events,
        }
    }

    fn early_forbidden_word_for_test() -> String {
        // Construct dynamically so no forbidden early-volume identifier appears in source.
        let bytes = [0x6eu8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
        String::from_utf8(bytes.to_vec()).expect("valid utf8")
    }

    #[test]
    fn normal_timeline_compiles_monotonically() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        let compiled = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("compile normal act");

        assert_eq!(compiled.frames.len(), 4);
        assert!(compiled.total_duration_ms > 0);
        assert_eq!(compiled.blocking_duration_ms, compiled.total_duration_ms);
        assert!(
            compiled
                .frames
                .windows(2)
                .all(|w| w[0].frame_ms < w[1].frame_ms && w[0].end_ms <= w[1].frame_ms)
        );
        assert!(
            validate_cue_timeline(&compiled.act_id, &compiled.frames, compiled.speed_mode).is_ok()
        );
    }

    #[test]
    fn viseme_hints_and_subtitles_align_without_raw_tags() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        let compiled = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("compile act");

        let stelle_frame = &compiled.frames[1];
        assert!(!stelle_frame.subtitle_text.contains("[sigh]"));
        assert_eq!(
            stelle_frame.subtitle_text,
            "Did someone leave the kettle humming?"
        );
        assert!(stelle_frame.non_verbal_caption.is_some());
        assert_eq!(stelle_frame.viseme_hint.channel, "aa");
        assert!(stelle_frame.viseme_hint.weight >= 0.45);
        assert!(stelle_frame.viseme_hint.pose.happy >= 0.8);
    }

    #[test]
    fn camera_shots_switch_across_all_five_variants() {
        let report = run_stage3d_theater_showcase();
        assert_eq!(report.camera_shots_used.len(), 5);
        for shot in CameraShotKind::ALL {
            assert!(
                report.camera_shots_used.contains(&shot),
                "missing camera shot {shot:?}"
            );
        }
    }

    #[test]
    fn adaptive_music_emits_boss_phase_stinger_and_ducks_voice() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        let compiled = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("compile act");

        let boss_frame = &compiled.frames[2];
        assert_eq!(boss_frame.camera_shot, CameraShotKind::BossPhaseReveal);
        assert_eq!(boss_frame.music_state, MusicState::BossPhaseTwoTransition);
        assert!(boss_frame.vfx_choreography.is_some());
        assert!(
            compiled
                .music_events
                .iter()
                .any(|ev| matches!(ev, MusicCueEvent::FireStinger { .. }))
        );
        assert!(
            (boss_frame.music_gain_db - DEFAULT_DUCK_ATTENUATION_DB).abs() < 0.01,
            "expected ducking around {DEFAULT_DUCK_ATTENUATION_DB} dB, got {}",
            boss_frame.music_gain_db
        );
    }

    #[test]
    fn spoiler_firewall_rejects_future_book_ordinal() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            2,
        );
        let err = player
            .compile_act(&sample_act("book-03", 1), WorldAlbum::Xlu)
            .expect_err("book 3 must be blocked when max_unlocked_book == 2");
        assert!(matches!(
            err,
            TheaterPlayerError::SpoilerFirewallBreach {
                book_ordinal: 3,
                max_unlocked_book: 2,
                ..
            }
        ));
    }

    #[test]
    fn spoiler_firewall_rejects_unknown_volume_fail_closed() {
        assert_eq!(volume_book_ordinal("book-99-unreleased"), 99);
        assert_eq!(volume_book_ordinal("mystery-codex"), u32::MAX);

        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            5,
        );
        let err = player
            .compile_act(&sample_act("mystery-codex", 1), WorldAlbum::Amp)
            .expect_err("unknown volume must fail closed");
        assert!(matches!(
            err,
            TheaterPlayerError::SpoilerFirewallBreach {
                book_ordinal: u32::MAX,
                max_unlocked_book: 5,
                ..
            }
        ));
    }

    #[test]
    fn spoiler_firewall_rejects_early_volume_forbidden_term() {
        let mut act = sample_act("book-01", 1);
        act.beats[0].text = format!("A whisper named {}.", early_forbidden_word_for_test());

        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            5,
        );
        let err = player
            .compile_act(&act, WorldAlbum::Hss)
            .expect_err("forbidden early-volume term must be blocked");
        assert!(matches!(
            err,
            TheaterPlayerError::SpoilerFirewallBreach { .. }
        ));
    }

    #[test]
    fn commercial_gate_rejects_cloned_voice_without_design_prompt() {
        let mut manifest = OfflineVoiceManifest::canonical();
        manifest.insert(
            VoiceProfileRef::new("stelle", "Stelle", "vb-stelle-en-01", true, "")
                .with_offline_asset_path("local_mirror/voices/stelle.voicebox.zip"),
        );

        let player = Stage3dTheaterPlayer::with_manifest(
            manifest,
            PronunciationLexicon::canonical(),
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let err = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect_err("missing design prompt must fail closed under Commercial");
        assert!(matches!(
            err,
            TheaterPlayerError::CommercialLicenseLeak { .. }
        ));
    }

    #[test]
    fn commercial_gate_rejects_cloned_voice_with_non_canonical_fallback() {
        let mut manifest = OfflineVoiceManifest::canonical();
        manifest.insert(
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle-en-01",
                true,
                "alto female voice, deadpan",
            )
            .with_offline_asset_path("local_mirror/voices/stelle.voicebox.zip")
            .with_fallback_narrator_id("unauthorized-voice-id"),
        );

        let player = Stage3dTheaterPlayer::with_manifest(
            manifest,
            PronunciationLexicon::canonical(),
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let err = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect_err("non-canonical fallback must fail closed under Commercial");
        assert!(matches!(
            err,
            TheaterPlayerError::CommercialLicenseLeak { .. }
        ));
    }

    #[test]
    fn commercial_gate_strict_mode_rejects_non_commercial_cast_entry() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        )
        .with_strict_commercial_cast(true);

        let err = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect_err("strict commercial cast must reject non_commercial_only cast entries");
        assert!(matches!(
            err,
            TheaterPlayerError::CommercialLicenseLeak { .. }
        ));
    }

    #[test]
    fn commercial_gate_resolves_backed_clones_to_canonical_narrator() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let compiled = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("backed clones should resolve via fallback");

        assert!(compiled.commercial_gate_report.passed);
        assert_eq!(compiled.commercial_gate_report.substituted_count, 2);
        let stelle = &compiled.frames[1];
        assert!(stelle.fallback_applied);
        assert_eq!(stelle.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
        assert_eq!(
            stelle.voice_resolution_mode,
            VoiceResolutionMode::OmniVoiceDesignFallback
        );
    }

    #[test]
    fn non_commercial_allows_cloned_voices_with_attribution() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        let compiled = player
            .compile_act(&sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("non-commercial compile succeeds");

        assert!(compiled.commercial_gate_report.passed);
        assert_eq!(
            compiled.commercial_gate_report.attribution_required_count,
            2
        );
        assert!(!compiled.frames[1].fallback_applied);
        assert_eq!(
            compiled.frames[1].voice_resolution_mode,
            VoiceResolutionMode::ClonedOfflineProfile
        );
    }

    #[test]
    fn turbo_2x_halves_duration_and_preserves_frame_order() {
        let act = sample_act("book-01", 1);
        let normal = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        )
        .compile_act(&act, WorldAlbum::Hss)
        .expect("normal");
        let turbo = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Turbo2x,
            DistributionProfile::NonCommercial,
            1,
        )
        .compile_act(&act, WorldAlbum::Hss)
        .expect("turbo");

        assert_eq!(turbo.frames.len(), normal.frames.len());
        assert!(turbo.total_duration_ms < normal.total_duration_ms);
        assert!(turbo.total_duration_ms * 2 >= normal.total_duration_ms);
        assert!(turbo.total_duration_ms <= normal.total_duration_ms.div_ceil(2) + 8);
        assert_eq!(turbo.blocking_duration_ms, turbo.total_duration_ms);
    }

    #[test]
    fn skip_instant_has_zero_latency_and_zero_vfx_blocking() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::SkipInstant,
            DistributionProfile::Commercial,
            1,
        );
        let compiled = player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("skip compile");

        assert_eq!(compiled.total_duration_ms, 0);
        assert_eq!(compiled.blocking_duration_ms, 0);
        assert!(compiled.frames.iter().all(|f| {
            f.frame_ms == 0
                && f.duration_ms == 0
                && f.end_ms == 0
                && f.vfx_choreography
                    .as_ref()
                    .is_none_or(|c| c.blocking_duration_ms == 0)
        }));

        let emitted = player.step_ms(0).expect("skip emit immediately");
        assert_eq!(emitted.len(), 4);
        assert!(player.is_act_finished());
    }

    #[test]
    fn seek_ms_rejects_non_monotonic_backwards_seek() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("load act");

        let first = player.seek_ms(1_000).expect("forward seek");
        assert!(!first.is_empty());
        let err = player
            .seek_ms(500)
            .expect_err("backwards seek must fail closed");
        assert_eq!(
            err,
            TheaterPlayerError::NonMonotonicSeek {
                current_ms: 1_000,
                requested_ms: 500,
            }
        );
    }

    #[test]
    fn select_act_rejects_out_of_range_and_empty_player_errors() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        assert_eq!(
            player.seek_ms(0).expect_err("empty seek"),
            TheaterPlayerError::EmptyTimeline
        );
        assert_eq!(
            player.select_act(0).expect_err("empty select"),
            TheaterPlayerError::ActIndexOutOfRange {
                index: 0,
                total_acts: 0,
            }
        );

        player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("load act");
        assert_eq!(
            player.select_act(2).expect_err("out of range"),
            TheaterPlayerError::ActIndexOutOfRange {
                index: 2,
                total_acts: 1,
            }
        );
    }

    #[test]
    fn set_speed_recompiles_without_double_emitting_frames() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("load act");

        let first = player.step_ms(0).expect("emit first frame");
        assert_eq!(first.len(), 1);
        player
            .set_speed(PlaybackSpeedMode::Turbo2x)
            .expect("switch to turbo");
        assert_eq!(player.speed_mode(), PlaybackSpeedMode::Turbo2x);
        assert_eq!(player.emitted_frame_count(), 1);

        let rest = player
            .step_ms(100_000)
            .expect("drain remaining turbo frames");
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[0].audio_cue_id, "b-02");
        assert!(player.is_act_finished());
    }

    #[test]
    fn digest_is_deterministic_and_sensitive_to_parameters() {
        let act = sample_act("book-01", 1);
        let p_a = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let p_b = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let c_a = p_a.compile_act(&act, WorldAlbum::Hss).expect("a");
        let c_b = p_b.compile_act(&act, WorldAlbum::Hss).expect("b");
        let c_turbo = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Turbo2x,
            DistributionProfile::Commercial,
            1,
        )
        .compile_act(&act, WorldAlbum::Hss)
        .expect("turbo");
        let c_nc = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        )
        .compile_act(&act, WorldAlbum::Hss)
        .expect("nc");
        let c_book2 = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            2,
        )
        .compile_act(&act, WorldAlbum::Hss)
        .expect("book2");

        assert_eq!(c_a.digest, c_b.digest);
        assert_ne!(c_a.digest, c_turbo.digest);
        assert_ne!(c_a.digest, c_nc.digest);
        assert_ne!(c_a.digest, c_book2.digest);
    }

    #[test]
    fn serde_json_round_trips_core_types_and_player_state() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let compiled = player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("load act")
            .clone();
        let _ = player.step_ms(500).expect("step");

        let c_json = serde_json::to_string(&compiled).expect("serialize compiled");
        let c_rt: CompiledActTimeline =
            serde_json::from_str(&c_json).expect("deserialize compiled");
        assert_eq!(c_rt, compiled);

        let p_json = serde_json::to_string(&player).expect("serialize player");
        let p_rt: Stage3dTheaterPlayer = serde_json::from_str(&p_json).expect("deserialize player");
        assert_eq!(p_rt, player);
        assert_eq!(p_rt.playback_digest(), player.playback_digest());

        let report = run_stage3d_theater_showcase();
        let r_json = serde_json::to_string(&report).expect("serialize report");
        let r_rt: Stage3dTheaterReport = serde_json::from_str(&r_json).expect("deserialize report");
        assert_eq!(r_rt, report);
    }

    #[test]
    fn showcase_report_satisfies_all_invariants() {
        let report = run_stage3d_theater_showcase();
        assert_eq!(report.act_id, "book-01-act-01");
        assert_eq!(report.frame_count, 5);
        assert!(report.normal_duration_ms > report.turbo_duration_ms);
        assert!(report.turbo_duration_ms > 0);
        assert_eq!(report.skip_duration_ms, 0);
        assert_eq!(report.skip_blocking_ms, 0);
        assert!(report.all_frames_spoiler_safe);
        assert!(report.commercial_gate_passed);
        assert_eq!(report.commercial_fallback_count, 3);
        assert!(report.vfx_choreography_count >= 2);
        assert!(
            report
                .music_states_visited
                .contains(&MusicState::BossPhaseTwoTransition)
        );
        assert_ne!(report.normal_digest, report.turbo_digest);
        assert_ne!(report.normal_digest, report.skip_digest);
    }

    #[test]
    fn step_ms_saturates_cleanly_at_u64_max() {
        let mut player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        player
            .compile_and_load_act(sample_act("book-01", 1), WorldAlbum::Hss)
            .expect("load act");

        let all = player.step_ms(u64::MAX).expect("saturate step");
        assert_eq!(all.len(), 4);
        assert_eq!(player.cursor_ms(), u64::MAX);
        assert!(player.is_act_finished());
        assert!(
            player
                .step_ms(u64::MAX)
                .expect("idempotent tail")
                .is_empty()
        );
    }

    #[test]
    fn invalid_schema_version_fails_closed() {
        let mut act = sample_act("book-01", 1);
        act.schema_version = "9.9".to_owned();
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::NonCommercial,
            1,
        );
        let err = player
            .compile_act(&act, WorldAlbum::Hss)
            .expect_err("bad schema version must fail");
        assert!(matches!(err, TheaterPlayerError::InvalidActSchema { .. }));
    }

    #[test]
    fn compile_act_with_destination_cues_wires_all_six_destinations() {
        let player = Stage3dTheaterPlayer::new(
            PlaybackSpeedMode::Normal1x,
            DistributionProfile::Commercial,
            1,
        );
        let act = sample_act("book-01", 1);
        for dest in StagePlanetaryDestination::ALL {
            let (compiled, cues) = compile_act_with_destination_cues(&player, &act, dest, false)
                .expect("destination compile");
            assert_eq!(compiled.frames.len(), cues.len());
            assert!(cues.iter().all(|c| c.spoiler_safe));
            assert!(
                cues.iter()
                    .all(|c| c.lighting_preset_id == dest.lighting_preset_id())
            );
            assert!(cues.iter().all(|c| c.lighting_preset_id.is_ascii()));
            for cue in &cues {
                if let Some(hook) = &cue.narrator_cue {
                    assert_eq!(hook.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
                }
            }
            let (_, calm_cues) = compile_act_with_destination_cues(&player, &act, dest, true)
                .expect("calm destination compile");
            assert!(calm_cues.iter().all(|c| c.reduced_motion_calm));
            assert_ne!(
                destination_cues_digest(&cues),
                destination_cues_digest(&calm_cues)
            );
        }
    }
}
