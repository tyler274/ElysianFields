//! Integration QA tests for Stage3D play choreography validation, cue timeline
//! monotonicity, stem polyphony bounds, VRM pose mapping, and spoiler firewall.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DEFAULT_STEM_GAIN_BPS, DistributionProfile,
    MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, MIN_ACTIVE_STEM_CAP, Mood, Pace, STAGE3D_SCHEMA_VERSION,
    SceneEntry, SoundCueType, SoundEvent, Stage3dAct, Stage3dValidationError, StageCueWindow,
    StageTimelineBoundsError, StageZone, StemPolyphonyState, VocalFx, VoiceBaseline,
    check_spoiler_firewall, clamp_active_stem_cap_pure, clamp_stem_gain_bps_pure,
    map_beat_to_vrm_pose, validate_act, validate_cue_pair_monotonic_pure,
    validate_cue_timeline_slice, validate_cue_window_pure,
};

fn build_valid_act(volume_id: &str, profile: DistributionProfile) -> Stage3dAct {
    let mut blendshape_hint = BTreeMap::new();
    blendshape_hint.insert("mouthSmileLeft".to_owned(), 0.4);
    blendshape_hint.insert("eyeBlinkLeft".to_owned(), 0.2);

    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: volume_id.to_owned(),
        book_title: "Station Opening".to_owned(),
        act_number: 1,
        act_title: "Act One".to_owned(),
        narrator_persona: "aeon_aha".to_owned(),
        narrator_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
        distribution_profile: profile,
        cast: vec![
            CastEntry {
                id: "narrator".to_owned(),
                voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
                voicebox_zip: Some("audio/voices/narrator.zip".to_owned()),
                avatar_path: Some("art/avatars/narrator.vrm".to_owned()),
                baseline: VoiceBaseline::Measured,
                style: "dry".to_owned(),
                non_commercial_only: false,
                default_stage_zone: StageZone::OffstageNarrator,
            },
            CastEntry {
                id: "stelle".to_owned(),
                voice_id: "stelle-design".to_owned(),
                voicebox_zip: None,
                avatar_path: Some("art/avatars/stelle.vrm".to_owned()),
                baseline: VoiceBaseline::Neutral,
                style: "deadpan".to_owned(),
                non_commercial_only: false,
                default_stage_zone: StageZone::Center,
            },
        ],
        scenes: vec![SceneEntry {
            scene_id: "s01".to_owned(),
            chapter_id: "ch01".to_owned(),
            title: "Arrival Bay".to_owned(),
            pov: "stelle".to_owned(),
            location: "Concourse".to_owned(),
            lighting_mood: "cool".to_owned(),
            participants: vec!["stelle".to_owned()],
        }],
        beats: vec![BeatEntry {
            audio_cue_id: "cue-001".to_owned(),
            chapter_id: "ch01".to_owned(),
            scene_id: "s01".to_owned(),
            speaker: "stelle".to_owned(),
            is_frame_narrator: false,
            kind: BeatKind::Dialogue,
            stage_zone: StageZone::Center,
            stereo_pan: 0.0,
            camera_shot: CameraShot::MediumTwoShot,
            lighting_mood: "cool".to_owned(),
            mood: Mood::Relief,
            intensity: 1,
            pace: Pace::Normal,
            pause_ms: 250,
            nv_tags: vec!["[pause]".to_owned()],
            facial_expression: "neutral".to_owned(),
            blendshape_hint,
            vocal_fx: VocalFx::None,
            text: "Still standing.".to_owned(),
            omnivoice_performance_text: Some("Still standing.".to_owned()),
            qwen_performance_text: Some("Still standing.".to_owned()),
            qwen_instruct: None,
        }],
        sound_events: vec![SoundEvent {
            audio_cue_id: Some("cue-001".to_owned()),
            chapter_id: Some("ch01".to_owned()),
            scene_id: Some("s01".to_owned()),
            cue_type: SoundCueType::Amb,
            track_id: Some("concourse_hum".to_owned()),
            phase: Some(1),
            detail: None,
        }],
    }
}

#[test]
fn act_validation_schema_paths_licensing_and_bounds() {
    let base = build_valid_act("book-01", DistributionProfile::Commercial);
    assert!(validate_act(&base).is_ok());

    // Wrong schema version fails closed.
    let mut bad_schema = base.clone();
    bad_schema.schema_version = "9.9".to_owned();
    assert!(
        validate_act(&bad_schema)
            .unwrap_err()
            .iter()
            .any(|e| { matches!(e, Stage3dValidationError::UnsupportedSchemaVersion { .. }) })
    );

    // Duplicate cast and scene IDs fail closed.
    let mut dup_cast = base.clone();
    dup_cast.cast.push(dup_cast.cast[0].clone());
    assert!(
        validate_act(&dup_cast)
            .unwrap_err()
            .iter()
            .any(|e| { matches!(e, Stage3dValidationError::DuplicateCastId { .. }) })
    );
    let mut dup_scene = base.clone();
    dup_scene.scenes.push(dup_scene.scenes[0].clone());
    assert!(
        validate_act(&dup_scene)
            .unwrap_err()
            .iter()
            .any(|e| { matches!(e, Stage3dValidationError::DuplicateSceneId { .. }) })
    );

    // Unknown scene/speaker, invalid pan, intensity, and blendshape weight fail closed.
    let mut bad_beat = base.clone();
    bad_beat.beats[0].scene_id = "missing_scene".to_owned();
    bad_beat.beats[0].speaker = "missing_speaker".to_owned();
    bad_beat.beats[0].stereo_pan = f32::NAN;
    bad_beat.beats[0].intensity = 3;
    bad_beat.beats[0]
        .blendshape_hint
        .insert("browInnerUp".to_owned(), 1.5);
    let errs = validate_act(&bad_beat).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::UnknownSceneReference { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::UnknownSpeakerReference { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidStereoPan { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidIntensity { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidBlendshapeWeight { .. }))
    );

    // Unsafe asset paths fail closed.
    for bad_path in [
        "/abs/path.vrm",
        "../escape.vrm",
        "win\\path.vrm",
        "C:/drive.vrm",
        "  ",
    ] {
        let mut bad_asset = base.clone();
        bad_asset.cast[1].avatar_path = Some(bad_path.to_owned());
        assert!(
            validate_act(&bad_asset)
                .unwrap_err()
                .iter()
                .any(|e| { matches!(e, Stage3dValidationError::InvalidAssetPath { .. }) }),
            "expected InvalidAssetPath for {bad_path:?}"
        );
    }

    // Commercial profile rejects non_commercial_only voices; NonCommercial allows them.
    let mut nc_voice = base.clone();
    nc_voice.cast[1].non_commercial_only = true;
    assert!(validate_act(&nc_voice).unwrap_err().iter().any(|e| {
        matches!(
            e,
            Stage3dValidationError::CommercialVoiceLicenseViolation { .. }
        )
    }));
    nc_voice.distribution_profile = DistributionProfile::NonCommercial;
    assert!(validate_act(&nc_voice).is_ok());
}

#[test]
fn spoiler_firewall_blocks_early_volumes_and_unlocks_book_5a() {
    let gated = concat!("ni", "hilux");
    let gated_upper = gated.to_ascii_uppercase();

    for vol in [
        "book-01", "book-02", "book-03", "book-04a", "book-04b", "n1-1", "n4-2", "nc1",
    ] {
        let mut act = build_valid_act(vol, DistributionProfile::NonCommercial);
        act.beats[0].text = format!("Hint of {gated}");
        let errs = check_spoiler_firewall(&act).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| matches!(e, Stage3dValidationError::SpoilerFirewallViolation { .. })),
            "expected spoiler block for {vol}"
        );

        let mut act_title_leak = build_valid_act(vol, DistributionProfile::NonCommercial);
        act_title_leak.act_title = gated_upper.clone();
        assert!(check_spoiler_firewall(&act_title_leak).is_err());

        let mut scene_leak = build_valid_act(vol, DistributionProfile::NonCommercial);
        scene_leak.scenes[0].title = format!("Hall of {gated}");
        assert!(check_spoiler_firewall(&scene_leak).is_err());

        let mut perf_leak = build_valid_act(vol, DistributionProfile::NonCommercial);
        perf_leak.beats[0].omnivoice_performance_text = Some(gated.to_owned());
        perf_leak.beats[0].qwen_performance_text = Some(gated.to_owned());
        assert_eq!(check_spoiler_firewall(&perf_leak).unwrap_err().len(), 2);
    }

    for unlocked in ["book-05a", "book-05b"] {
        let mut act = build_valid_act(unlocked, DistributionProfile::NonCommercial);
        act.beats[0].text = format!("Reveal {gated}");
        assert!(check_spoiler_firewall(&act).is_ok());
    }
}

#[test]
fn cue_timeline_monotonicity_gain_clamp_and_stem_polyphony() {
    let c0 = StageCueWindow {
        start_ms: 0,
        end_ms: 500,
    };
    let c1 = StageCueWindow {
        start_ms: 500,
        end_ms: 900,
    };
    let c2 = StageCueWindow {
        start_ms: 900,
        end_ms: 900,
    };
    assert_eq!(c0.duration_ms(), Some(500));
    assert_eq!(validate_cue_window_pure(c0), Ok(500));
    assert_eq!(validate_cue_pair_monotonic_pure(c0, c1), Ok(400));
    assert_eq!(validate_cue_timeline_slice(&[]), Ok(0));
    assert_eq!(validate_cue_timeline_slice(&[c0, c1, c2]), Ok(3));

    let inverted = StageCueWindow {
        start_ms: 400,
        end_ms: 100,
    };
    assert_eq!(
        validate_cue_window_pure(inverted),
        Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: 400,
            end_ms: 100
        })
    );
    let regress = StageCueWindow {
        start_ms: 499,
        end_ms: 600,
    };
    assert_eq!(
        validate_cue_pair_monotonic_pure(c1, regress),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 500,
            next_start_ms: 499
        })
    );

    // Stem gain and polyphony cap clamping.
    assert_eq!(clamp_stem_gain_bps_pure(0), 0);
    assert_eq!(
        clamp_stem_gain_bps_pure(DEFAULT_STEM_GAIN_BPS),
        DEFAULT_STEM_GAIN_BPS
    );
    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);
    assert_eq!(clamp_active_stem_cap_pure(0), MIN_ACTIVE_STEM_CAP);
    assert_eq!(clamp_active_stem_cap_pure(u16::MAX), MAX_ACTIVE_STEMS);

    let mut pool = StemPolyphonyState::new(3);
    assert_eq!(
        pool.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
    for _ in 0..3 {
        pool = pool.acquire_one_checked().expect("acquire");
    }
    assert_eq!(
        pool.acquire_one_checked(),
        Err(StageTimelineBoundsError::StemPolyphonyExceeded { active: 3, cap: 3 })
    );
    for _ in 0..3 {
        pool = pool.release_one_checked().expect("release");
    }
    assert_eq!(pool.active, 0);
}

#[test]
fn vrm_expression_pose_mapping_is_bounded_and_deterministic() {
    let act = build_valid_act("book-01", DistributionProfile::Commercial);
    let json = serde_json::to_string(&act).expect("serialize act");
    let restored: Stage3dAct = serde_json::from_str(&json).expect("deserialize act");
    assert_eq!(restored, act);
    assert!(validate_act(&restored).is_ok());

    for mood in [
        Mood::Neutral,
        Mood::Relief,
        Mood::Suspicion,
        Mood::Joy,
        Mood::Fear,
        Mood::Anger,
        Mood::Sadness,
    ] {
        let mut beat = act.beats[0].clone();
        beat.mood = mood;
        for intensity in 0..=2u8 {
            beat.intensity = intensity;
            let p1 = map_beat_to_vrm_pose(&beat);
            let p2 = map_beat_to_vrm_pose(&beat);
            assert_eq!(p1, p2);
            for w in [
                p1.happy,
                p1.angry,
                p1.sad,
                p1.relaxed,
                p1.surprised,
                p1.aa,
                p1.ih,
                p1.ou,
                p1.ee,
                p1.oh,
                p1.blink,
            ] {
                assert!(w.is_finite() && (0.0..=1.0).contains(&w));
            }
            assert!(p1.head_nod_deg.is_finite() && p1.head_nod_deg.abs() <= 15.0);
            assert!(p1.head_tilt_deg.is_finite() && p1.head_tilt_deg.abs() <= 15.0);
        }
    }
}
