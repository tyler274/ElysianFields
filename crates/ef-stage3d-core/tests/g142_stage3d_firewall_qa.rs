//! G142.30 QA test suite for `ef-stage3d-core`:
//! - Book 1-4B Spoiler Firewall (including case and invisible format-char obfuscation)
//! - Book 5A+ unlock behavior
//! - Schema, path-safety, licensing, foreign-key, camera/pan/intensity/blendshape bounds
//! - Monotonic cue window timeline and stem polyphony bounds
//! - Deterministic VRM mapping and JSON round-trip digests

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

fn restricted_term() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

fn restricted_term_with_format(sep: &str) -> String {
    ["Ni", sep, "hi", sep, "lux"].concat()
}

fn canonical_digest_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn sample_cast() -> Vec<CastEntry> {
    vec![
        CastEntry {
            id: "narrator".to_owned(),
            voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
            voicebox_zip: None,
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "wry cosmic storyteller".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::OffstageNarrator,
        },
        CastEntry {
            id: "stelle".to_owned(),
            voice_id: "voice-stelle-demo".to_owned(),
            voicebox_zip: Some("local_mirror/voices/stelle.voicebox.zip".to_owned()),
            avatar_path: Some("art/avatars/stelle.vrm".to_owned()),
            baseline: VoiceBaseline::Neutral,
            style: "deadpan".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::Center,
        },
    ]
}

fn sample_scene() -> SceneEntry {
    SceneEntry {
        scene_id: "s-01".to_owned(),
        chapter_id: "ch-01".to_owned(),
        title: "Storage Bay".to_owned(),
        pov: "stelle".to_owned(),
        location: "Herta Space Station".to_owned(),
        lighting_mood: "cool_emergency".to_owned(),
        participants: vec!["stelle".to_owned()],
    }
}

fn sample_beat() -> BeatEntry {
    let mut blendshape_hint = BTreeMap::new();
    blendshape_hint.insert("mouthSmileLeft".to_owned(), 0.4);
    blendshape_hint.insert("mouthSmileRight".to_owned(), 0.6);
    blendshape_hint.insert("jawOpen".to_owned(), 0.25);
    BeatEntry {
        audio_cue_id: "b-01".to_owned(),
        chapter_id: "ch-01".to_owned(),
        scene_id: "s-01".to_owned(),
        speaker: "stelle".to_owned(),
        is_frame_narrator: false,
        kind: BeatKind::Dialogue,
        stage_zone: StageZone::Center,
        stereo_pan: -0.15,
        camera_shot: CameraShot::MediumTwoShot,
        lighting_mood: "cool_emergency".to_owned(),
        mood: Mood::Relief,
        intensity: 1,
        pace: Pace::Normal,
        pause_ms: 250,
        nv_tags: vec!["[sigh]".to_owned(), "[smile]".to_owned()],
        facial_expression: "relaxed".to_owned(),
        blendshape_hint,
        vocal_fx: VocalFx::None,
        text: "Looks like the door finally opened.".to_owned(),
        omnivoice_performance_text: Some("[sigh] Looks like the door finally opened.".to_owned()),
        qwen_performance_text: Some("Looks like the door finally opened.".to_owned()),
        qwen_instruct: Some("calm dry relief".to_owned()),
    }
}

fn valid_act(volume_id: &str) -> Stage3dAct {
    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: volume_id.to_owned(),
        book_title: "Book One".to_owned(),
        act_number: 1,
        act_title: "Act One".to_owned(),
        narrator_persona: "aeon_aha".to_owned(),
        narrator_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
        distribution_profile: DistributionProfile::Commercial,
        cast: sample_cast(),
        scenes: vec![sample_scene()],
        beats: vec![sample_beat()],
        sound_events: vec![SoundEvent {
            audio_cue_id: Some("sfx-01".to_owned()),
            chapter_id: Some("ch-01".to_owned()),
            scene_id: Some("s-01".to_owned()),
            cue_type: SoundCueType::Sfx,
            track_id: Some("sfx:bulkhead_open".to_owned()),
            phase: None,
            detail: Some("Pneumatic seal releases.".to_owned()),
        }],
    }
}

#[test]
fn firewall_blocks_all_early_volume_ids_and_prefixes() {
    let early_volumes = [
        "book-01",
        "book-02",
        "book-03",
        "book-04a",
        "book-04b",
        " BOOK-04B ",
        "n1-1",
        "n2-side",
        "n3-1",
        "n4-epilogue",
        "nc1",
        "nc3",
        "NC2",
    ];

    for volume in early_volumes {
        let mut act = valid_act(volume);
        act.beats[0].text = format!("Whispers of {} echo down the corridor.", restricted_term());
        let errs = check_spoiler_firewall(&act).expect_err("early volume must fail firewall");
        assert!(
            errs.iter().any(|e| matches!(
                e,
                Stage3dValidationError::SpoilerFirewallViolation { location, .. }
                if location == "beats[b-01].text"
            )),
            "expected beats[b-01].text violation for volume `{volume}`, got {errs:?}"
        );
    }
}

#[test]
fn firewall_blocks_case_and_invisible_format_obfuscations_across_fields() {
    let payloads = [
        restricted_term().to_ascii_uppercase(),
        restricted_term_with_format("\u{00AD}"),
        restricted_term_with_format("\u{200B}"),
        restricted_term_with_format("\u{200C}"),
        restricted_term_with_format("\u{200F}"),
        restricted_term_with_format("\u{202A}"),
        restricted_term_with_format("\u{202E}"),
        restricted_term_with_format("\u{2066}"),
        restricted_term_with_format("\u{2069}"),
        restricted_term_with_format("\u{FEFF}"),
    ];

    for payload in &payloads {
        let mut act = valid_act("book-03");
        act.act_title = payload.clone();
        act.book_title = payload.clone();
        act.narrator_persona = payload.clone();
        act.scenes[0].title = payload.clone();
        act.scenes[0].pov = payload.clone();
        act.scenes[0].location = payload.clone();
        act.beats[0].text = payload.clone();
        act.beats[0].qwen_performance_text = Some(payload.clone());
        act.beats[0].omnivoice_performance_text = Some(payload.clone());
        act.beats[0].qwen_instruct = Some(payload.clone());
        act.sound_events[0].track_id = Some(payload.clone());
        act.sound_events[0].detail = Some(payload.clone());

        let errs = check_spoiler_firewall(&act).expect_err("obfuscated token must fail firewall");
        assert_eq!(
            errs.len(),
            12,
            "expected all 12 checked fields to trigger for obfuscation payload"
        );
        let locations: Vec<&str> = errs
            .iter()
            .filter_map(|e| match e {
                Stage3dValidationError::SpoilerFirewallViolation { location, .. } => {
                    Some(location.as_str())
                }
                _ => None,
            })
            .collect();
        for expected_loc in [
            "act_title",
            "book_title",
            "narrator_persona",
            "scenes[s-01].title",
            "scenes[s-01].pov",
            "scenes[s-01].location",
            "beats[b-01].text",
            "beats[b-01].qwen_performance_text",
            "beats[b-01].omnivoice_performance_text",
            "beats[b-01].qwen_instruct",
            "sound_events[0].track_id",
            "sound_events[0].detail",
        ] {
            assert!(
                locations.contains(&expected_loc),
                "missing expected violation location `{expected_loc}` in {locations:?}"
            );
        }
    }
}

#[test]
fn firewall_blocks_rlo_reversed_and_metadata_tokens_early_and_unlocks_book_5a() {
    let reversed: String = restricted_term().chars().rev().collect();
    let rlo_payloads = [
        ["\u{202E}", reversed.as_str(), "\u{202C}"].concat(),
        ["\u{202B}", reversed.as_str(), "\u{202C}"].concat(),
        ["\u{2067}", reversed.as_str(), "\u{2069}"].concat(),
        ["prefix \u{202E}", reversed.as_str(), "\u{202C} suffix"].concat(),
    ];

    for volume in ["book-01", "book-04b", "n1-1", "n4-1", "nc1"] {
        for payload in &rlo_payloads {
            let mut act = valid_act(volume);
            act.scenes[0].pov = payload.clone();
            act.sound_events[0].track_id = Some(payload.clone());
            act.beats[0].text = payload.clone();

            let errs = check_spoiler_firewall(&act)
                .expect_err("RLO-reversed token must fail early-volume firewall");
            let locations: Vec<&str> = errs
                .iter()
                .filter_map(|e| match e {
                    Stage3dValidationError::SpoilerFirewallViolation { location, .. } => {
                        Some(location.as_str())
                    }
                    _ => None,
                })
                .collect();
            for expected_loc in [
                "scenes[s-01].pov",
                "sound_events[0].track_id",
                "beats[b-01].text",
            ] {
                assert!(
                    locations.contains(&expected_loc),
                    "missing `{expected_loc}` for volume `{volume}` in {locations:?}"
                );
            }
        }
    }

    // Book 5A+ unlocks RLO-reversed and metadata fields as well.
    let rlo_text = ["\u{202E}", reversed.as_str(), "\u{202C}"].concat();
    for volume in ["book-05a", "book-05b", "n5-1"] {
        let mut act = valid_act(volume);
        act.scenes[0].pov = rlo_text.clone();
        act.sound_events[0].track_id = Some(rlo_text.clone());
        act.beats[0].text = rlo_text.clone();
        assert_eq!(check_spoiler_firewall(&act), Ok(()));
    }
}

#[test]
fn firewall_unlocks_book_5a_5b_and_n5_volumes() {
    for volume in ["book-05a", "book-05b", "BOOK-05A", "n5-1"] {
        let mut act = valid_act(volume);
        act.narrator_persona = format!("aeon_aha_{}", restricted_term());
        act.beats[0].text = format!("The chronicle names {} openly.", restricted_term());
        assert_eq!(check_spoiler_firewall(&act), Ok(()));
        assert_eq!(validate_act(&act), Ok(()));
    }
}

#[test]
fn validate_act_rejects_schema_duplicates_foreign_keys_and_commercial_license() {
    let mut act = valid_act("book-01");
    assert_eq!(validate_act(&act), Ok(()));

    act.schema_version = "2.0".to_owned();
    let dup_cast = act.cast[1].clone();
    act.cast.push(dup_cast);
    act.cast[1].non_commercial_only = true;
    let dup_scene = act.scenes[0].clone();
    act.scenes.push(dup_scene);
    let mut bad_beat = act.beats[0].clone();
    bad_beat.audio_cue_id = "b-02".to_owned();
    bad_beat.scene_id = "missing-scene".to_owned();
    bad_beat.speaker = "missing-speaker".to_owned();
    act.beats.push(bad_beat);

    let errs = validate_act(&act).expect_err("expected multiple validation errors");
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::UnsupportedSchemaVersion { expected, actual }
        if *expected == "1.0" && actual == "2.0"
    )));
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::DuplicateCastId { cast_id } if cast_id == "stelle"
    )));
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::CommercialVoiceLicenseViolation { cast_id, .. }
        if cast_id == "stelle"
    )));
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::DuplicateSceneId { scene_id } if scene_id == "s-01"
    )));
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::UnknownSceneReference { audio_cue_id, scene_id }
        if audio_cue_id == "b-02" && scene_id == "missing-scene"
    )));
    assert!(errs.iter().any(|e| matches!(
        e,
        Stage3dValidationError::UnknownSpeakerReference { audio_cue_id, speaker }
        if audio_cue_id == "b-02" && speaker == "missing-speaker"
    )));

    // NonCommercial profile permits non_commercial_only voice entries.
    let mut nc_act = valid_act("book-01");
    nc_act.distribution_profile = DistributionProfile::NonCommercial;
    nc_act.cast[1].non_commercial_only = true;
    assert_eq!(validate_act(&nc_act), Ok(()));
}

#[test]
fn validate_act_rejects_unsafe_asset_paths() {
    let bad_paths = [
        "",
        "   ",
        "art/avatars/a\0b.vrm",
        "art/avatars/a\nb.vrm",
        "art\\avatars\\stelle.vrm",
        "/etc/passwd",
        "https://example.invalid/stelle.vrm",
        "C:/assets/stelle.vrm",
        "art/%2e%2e/secret.vrm",
        "art/%2Fsecret.vrm",
        "art/%5Csecret.vrm",
        "art/../secret.vrm",
    ];

    for bad in bad_paths {
        let mut act = valid_act("book-01");
        act.cast[1].avatar_path = Some(bad.to_owned());
        act.cast[1].voicebox_zip = Some(bad.to_owned());
        let errs = validate_act(&act).expect_err("unsafe path must fail validation");
        let path_errs = errs
            .iter()
            .filter(|e| matches!(e, Stage3dValidationError::InvalidAssetPath { .. }))
            .count();
        assert_eq!(
            path_errs, 2,
            "expected both avatar_path and voicebox_zip rejection for `{bad:?}`, got {errs:?}"
        );
    }
}

#[test]
fn validate_act_enforces_pan_intensity_and_blendshape_bounds() {
    for bad_pan in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.001, 1.001] {
        let mut act = valid_act("book-01");
        act.beats[0].stereo_pan = bad_pan;
        let errs = validate_act(&act).expect_err("out-of-range pan must fail");
        assert!(
            errs.iter()
                .any(|e| matches!(e, Stage3dValidationError::InvalidStereoPan { .. }))
        );
    }

    for bad_intensity in [3_u8, 10, u8::MAX] {
        let mut act = valid_act("book-01");
        act.beats[0].intensity = bad_intensity;
        let errs = validate_act(&act).expect_err("intensity > 2 must fail");
        assert!(errs.iter().any(|e| matches!(
            e,
            Stage3dValidationError::InvalidIntensity { value, .. } if *value == bad_intensity
        )));
    }

    for bad_weight in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.001, 1.001] {
        let mut act = valid_act("book-01");
        act.beats[0]
            .blendshape_hint
            .insert("jawOpen".to_owned(), bad_weight);
        let errs = validate_act(&act).expect_err("invalid blendshape weight must fail");
        assert!(errs.iter().any(|e| matches!(
            e,
            Stage3dValidationError::InvalidBlendshapeWeight { key, .. } if key == "jawOpen"
        )));
    }

    // Exact boundary values pass cleanly.
    let mut act = valid_act("book-01");
    act.beats[0].stereo_pan = -1.0;
    act.beats[0].intensity = 2;
    act.beats[0]
        .blendshape_hint
        .insert("jawOpen".to_owned(), 0.0);
    act.beats[0]
        .blendshape_hint
        .insert("eyeBlinkLeft".to_owned(), 1.0);
    assert_eq!(validate_act(&act), Ok(()));
}

#[test]
fn cue_timeline_and_stem_polyphony_bounds_hold() {
    assert_eq!(validate_cue_timeline_slice(&[]), Ok(0));

    let single = [StageCueWindow {
        start_ms: 100,
        end_ms: 100,
    }];
    assert_eq!(validate_cue_window_pure(single[0]), Ok(0));
    assert_eq!(validate_cue_timeline_slice(&single), Ok(1));

    let max_window = StageCueWindow {
        start_ms: u64::MAX,
        end_ms: u64::MAX,
    };
    assert_eq!(validate_cue_window_pure(max_window), Ok(0));

    let inverted = StageCueWindow {
        start_ms: 500,
        end_ms: 499,
    };
    assert_eq!(
        validate_cue_window_pure(inverted),
        Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: 500,
            end_ms: 499,
        })
    );

    let prev = StageCueWindow {
        start_ms: 200,
        end_ms: 600,
    };
    let same_start = StageCueWindow {
        start_ms: 200,
        end_ms: 800,
    };
    assert_eq!(validate_cue_pair_monotonic_pure(prev, same_start), Ok(600));

    let regressed = StageCueWindow {
        start_ms: 199,
        end_ms: 400,
    };
    assert_eq!(
        validate_cue_pair_monotonic_pure(prev, regressed),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 200,
            next_start_ms: 199,
        })
    );
    assert_eq!(
        validate_cue_timeline_slice(&[prev, same_start, regressed]),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 200,
            next_start_ms: 199,
        })
    );

    assert_eq!(clamp_stem_gain_bps_pure(0), 0);
    assert_eq!(
        clamp_stem_gain_bps_pure(DEFAULT_STEM_GAIN_BPS),
        DEFAULT_STEM_GAIN_BPS
    );
    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);

    assert_eq!(clamp_active_stem_cap_pure(0), MIN_ACTIVE_STEM_CAP);
    assert_eq!(clamp_active_stem_cap_pure(u16::MAX), MAX_ACTIVE_STEMS);

    let mut pool = StemPolyphonyState::new(u16::MAX);
    assert_eq!(pool.cap, MAX_ACTIVE_STEMS);
    assert_eq!(
        pool.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
    for expected in 1..=MAX_ACTIVE_STEMS {
        pool = pool.acquire_one_checked().expect("slot available");
        assert_eq!(pool.active, expected);
    }
    assert_eq!(
        pool.acquire_one_checked(),
        Err(StageTimelineBoundsError::StemPolyphonyExceeded {
            active: MAX_ACTIVE_STEMS,
            cap: MAX_ACTIVE_STEMS,
        })
    );
    for expected in (0..MAX_ACTIVE_STEMS).rev() {
        pool = pool.release_one_checked().expect("active slot present");
        assert_eq!(pool.active, expected);
    }
    assert_eq!(
        pool.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
}

#[test]
fn vrm_mapping_and_json_roundtrip_are_deterministic() {
    let act = valid_act("book-01");
    let json_a = serde_json::to_string(&act).expect("serialize act");
    let decoded: Stage3dAct = serde_json::from_str(&json_a).expect("deserialize act");
    let json_b = serde_json::to_string(&decoded).expect("re-serialize act");
    assert_eq!(json_a, json_b);
    assert_eq!(
        canonical_digest_64(json_a.as_bytes()),
        canonical_digest_64(json_b.as_bytes())
    );
    assert_eq!(decoded, act);

    let pose_a = map_beat_to_vrm_pose(&act.beats[0]);
    let pose_b = map_beat_to_vrm_pose(&decoded.beats[0]);
    assert_eq!(pose_a, pose_b);

    // Extreme/non-finite inputs still produce strictly bounded VRM outputs.
    let mut extreme = act.beats[0].clone();
    extreme.intensity = u8::MAX;
    extreme.nv_tags = vec![
        "[gasp]".to_owned(),
        "[laugh]".to_owned(),
        "[sigh]".to_owned(),
        "[blink]".to_owned(),
        "[whisper]".to_owned(),
        "[growl]".to_owned(),
        "[sob]".to_owned(),
    ];
    extreme
        .blendshape_hint
        .insert("jawOpen".to_owned(), f32::NAN);
    extreme
        .blendshape_hint
        .insert("mouthSmileLeft".to_owned(), 99.0);
    extreme
        .blendshape_hint
        .insert("browDownLeft".to_owned(), f32::INFINITY);
    extreme
        .blendshape_hint
        .insert("eyeWideLeft".to_owned(), -5.0);
    let p = map_beat_to_vrm_pose(&extreme);
    for w in [
        p.happy,
        p.angry,
        p.sad,
        p.relaxed,
        p.surprised,
        p.aa,
        p.ih,
        p.ou,
        p.ee,
        p.oh,
        p.blink,
    ] {
        assert!(w.is_finite() && (0.0..=1.0).contains(&w));
    }
    assert!(p.head_nod_deg.is_finite() && (-15.0..=15.0).contains(&p.head_nod_deg));
    assert!(p.head_tilt_deg.is_finite() && (-15.0..=15.0).contains(&p.head_tilt_deg));
}
