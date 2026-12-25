use ef_stage3d_core::{
    DistributionProfile, Mood, Stage3dAct, Stage3dValidationError, VrmExpressionPose,
    check_spoiler_firewall, map_beat_to_vrm_pose, validate_act,
};

const VALID_ACT_JSON: &str = r#"{
  "schema_version": "1.0",
  "volume_id": "book-01",
  "book_title": "Astral Overture",
  "act_number": 1,
  "act_title": "Quiet Before the Flare",
  "narrator_persona": "aeon_aha",
  "narrator_voice_id": "narrator-voice-001",
  "distribution_profile": "non_commercial",
  "cast": [
    {
      "id": "narrator",
      "voice_id": "narrator-voice-001",
      "voicebox_zip": "voices/narrator.zip",
      "avatar_path": "avatars/narrator.vrm",
      "baseline": "measured",
      "style": "wry cosmic storyteller",
      "non_commercial_only": true,
      "default_stage_zone": "offstage_narrator"
    },
    {
      "id": "stelle",
      "voice_id": "stelle-voice-002",
      "voicebox_zip": "voices/stelle.zip",
      "avatar_path": "avatars/stelle.vrm",
      "baseline": "low",
      "style": "deadpan dry warmth",
      "non_commercial_only": true,
      "default_stage_zone": "center"
    }
  ],
  "scenes": [
    {
      "scene_id": "sc-01-01",
      "chapter_id": "ch-01",
      "title": "Observation Deck",
      "pov": "stelle",
      "location": "Express Parlor Car",
      "lighting_mood": "starlight_cool",
      "participants": ["narrator", "stelle"]
    }
  ],
  "beats": [
    {
      "audio_cue_id": "b1-a1-0001",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "speaker": "narrator",
      "is_frame_narrator": true,
      "kind": "narration",
      "stage_zone": "offstage_narrator",
      "stereo_pan": 0.0,
      "camera_shot": "narrator_overlook",
      "lighting_mood": "starlight_cool",
      "mood": "relief",
      "intensity": 1,
      "pace": "slow",
      "pause_ms": 450,
      "nv_tags": ["[exhale]"],
      "facial_expression": "calm_smile",
      "blendshape_hint": {
        "mouthSmileLeft": 0.25,
        "mouthSmileRight": 0.25
      },
      "vocal_fx": "aeon_resonance",
      "text": "The rails gleamed between two stubborn constellations.",
      "omnivoice_performance_text": "[exhale] The rails gleamed between two stubborn constellations.",
      "qwen_performance_text": "The rails gleamed between two stubborn constellations.",
      "qwen_instruct": "measured, dry amusement"
    },
    {
      "audio_cue_id": "b1-a1-0002",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "speaker": "stelle",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "center",
      "stereo_pan": -0.15,
      "camera_shot": "closeup_dialogue",
      "lighting_mood": "warm_lamp",
      "mood": "joy",
      "intensity": 2,
      "pace": "normal",
      "pause_ms": 300,
      "nv_tags": ["[chuckle]"],
      "facial_expression": "dry_grin",
      "blendshape_hint": {
        "mouthSmileLeft": 0.7,
        "mouthSmileRight": 0.7,
        "jawOpen": 0.2
      },
      "vocal_fx": "none",
      "text": "Coffee first. Crisis second."
    }
  ],
  "sound_events": [
    {
      "audio_cue_id": "sfx-0001",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "cue_type": "music",
      "track_id": "overture_loop",
      "detail": "fade in over 2s"
    },
    {
      "cue_type": "boss_phase",
      "phase": 2
    }
  ]
}"#;

fn valid_act() -> Stage3dAct {
    serde_json::from_str(VALID_ACT_JSON).expect("valid fixture should deserialize cleanly")
}

#[test]
fn valid_act_deserializes_and_passes_validation() {
    let act = valid_act();
    assert_eq!(act.schema_version, "1.0");
    assert_eq!(act.sound_events.len(), 2);
    assert!(act.beats[0].omnivoice_performance_text.is_some());
    assert_eq!(act.beats[1].omnivoice_performance_text, None);
    assert_eq!(validate_act(&act), Ok(()));
}

#[test]
fn sound_events_default_to_empty_when_omitted() {
    let json = r#"{
      "schema_version": "1.0",
      "volume_id": "book-02",
      "book_title": "Glass Horizon",
      "act_number": 2,
      "act_title": "Lantern Drift",
      "narrator_persona": "aeon_aha",
      "narrator_voice_id": "narrator-voice-001",
      "distribution_profile": "commercial",
      "cast": [
        {
          "id": "narrator",
          "voice_id": "commercial-voice-001",
          "baseline": "neutral",
          "style": "calm",
          "non_commercial_only": false,
          "default_stage_zone": "offstage_narrator"
        }
      ],
      "scenes": [
        {
          "scene_id": "s1",
          "chapter_id": "c1",
          "title": "Harbor",
          "pov": "narrator",
          "location": "Dock",
          "lighting_mood": "amber"
        }
      ],
      "beats": []
    }"#;
    let act: Stage3dAct = serde_json::from_str(json).expect("minimal act should parse");
    assert!(act.sound_events.is_empty());
    assert!(act.scenes[0].participants.is_empty());
    assert_eq!(validate_act(&act), Ok(()));
}

#[test]
fn rejects_unsupported_schema_version() {
    let mut act = valid_act();
    act.schema_version = "2.0".to_owned();
    let errs = validate_act(&act).expect_err("version 2.0 must fail");
    assert!(errs.iter().any(|err| matches!(
        err,
        Stage3dValidationError::UnsupportedSchemaVersion { expected: "1.0", actual } if actual == "2.0"
    )));
}

#[test]
fn commercial_profile_fails_closed_on_non_commercial_cast() {
    let mut act = valid_act();
    act.distribution_profile = DistributionProfile::Commercial;
    let errs = validate_act(&act).expect_err("commercial profile must reject NC voices");
    let count = errs
        .iter()
        .filter(|err| {
            matches!(
                err,
                Stage3dValidationError::CommercialVoiceLicenseViolation { .. }
            )
        })
        .count();
    assert_eq!(count, 2);
}

#[test]
fn rejects_invalid_asset_paths() {
    let mut act = valid_act();
    act.cast[0].voicebox_zip = Some("/abs/path/voice.zip".to_owned());
    act.cast[0].avatar_path = Some("../escape/avatar.vrm".to_owned());
    act.cast[1].voicebox_zip = Some("C:\\windows\\voice.zip".to_owned());
    act.cast[1].avatar_path = Some("avatars\\nested.vrm".to_owned());

    let errs = validate_act(&act).expect_err("unsafe paths must fail");
    let path_errs = errs
        .iter()
        .filter(|err| matches!(err, Stage3dValidationError::InvalidAssetPath { .. }))
        .count();
    assert_eq!(path_errs, 4);
}

#[test]
fn rejects_unknown_foreign_keys_and_out_of_range_values() {
    let mut act = valid_act();
    act.beats[0].scene_id = "missing-scene".to_owned();
    act.beats[0].speaker = "missing-speaker".to_owned();
    act.beats[0].stereo_pan = 1.25;
    act.beats[0].intensity = 3;
    act.beats[0]
        .blendshape_hint
        .insert("jawOpen".to_owned(), 1.5);
    act.beats[1].stereo_pan = f32::NAN;
    act.beats[1]
        .blendshape_hint
        .insert("mouthFunnel".to_owned(), -0.1);

    let errs = validate_act(&act).expect_err("invalid beat fields must fail");
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::UnknownSceneReference { .. }))
    );
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::UnknownSpeakerReference { .. }))
    );
    assert!(errs.iter().any(|e| matches!(e, Stage3dValidationError::InvalidStereoPan { audio_cue_id, .. } if audio_cue_id == "b1-a1-0001")));
    assert!(errs.iter().any(|e| matches!(e, Stage3dValidationError::InvalidStereoPan { audio_cue_id, .. } if audio_cue_id == "b1-a1-0002")));
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidIntensity { .. }))
    );
    assert!(errs.iter().any(|e| matches!(e, Stage3dValidationError::InvalidBlendshapeWeight { key, .. } if key == "jawOpen")));
    assert!(errs.iter().any(|e| matches!(e, Stage3dValidationError::InvalidBlendshapeWeight { key, .. } if key == "mouthFunnel")));
}

#[test]
fn spoiler_firewall_blocks_early_volumes_and_allows_late_volume() {
    let mut early = valid_act();
    early.volume_id = "book-01".to_owned();
    early.beats[0].text = "They whispered the name NiHiLuX in the dark.".to_owned();
    early.beats[0].qwen_performance_text = Some("Nihilux approaches.".to_owned());
    early.scenes[0].title = "Echo of nihilux".to_owned();

    let errs = check_spoiler_firewall(&early).expect_err("early volume must fail firewall");
    assert_eq!(errs.len(), 3);
    assert!(validate_act(&early).is_err());

    let mut early_novella = valid_act();
    early_novella.volume_id = "n4-01".to_owned();
    early_novella.act_title = "Mask of Nihilux".to_owned();
    assert!(check_spoiler_firewall(&early_novella).is_err());

    let mut early_nc = valid_act();
    early_nc.volume_id = "nc2".to_owned();
    early_nc.beats[0].omnivoice_performance_text = Some("[whisper] nihilux".to_owned());
    assert!(check_spoiler_firewall(&early_nc).is_err());

    let mut late = valid_act();
    late.volume_id = "book-05b".to_owned();
    late.beats[0].text = "Nihilux stepped into the light.".to_owned();
    assert_eq!(check_spoiler_firewall(&late), Ok(()));
    assert_eq!(validate_act(&late), Ok(()));
}

fn assert_pose_in_bounds(pose: VrmExpressionPose) {
    for weight in [
        pose.happy,
        pose.angry,
        pose.sad,
        pose.relaxed,
        pose.surprised,
        pose.aa,
        pose.ih,
        pose.ou,
        pose.ee,
        pose.oh,
        pose.blink,
    ] {
        assert!(weight.is_finite());
        assert!(
            (0.0..=1.0).contains(&weight),
            "weight out of range: {weight}"
        );
    }
    assert!(pose.head_nod_deg.is_finite() && (-15.0..=15.0).contains(&pose.head_nod_deg));
    assert!(pose.head_tilt_deg.is_finite() && (-15.0..=15.0).contains(&pose.head_tilt_deg));
}

#[test]
fn vrm_mapper_produces_distinct_bounded_poses() {
    let base = valid_act();

    let mut joy = base.beats[1].clone();
    joy.mood = Mood::Joy;
    joy.intensity = 2;
    joy.nv_tags.clear();
    joy.blendshape_hint.clear();
    let joy_pose = map_beat_to_vrm_pose(&joy);
    assert_pose_in_bounds(joy_pose);

    let mut anger = joy.clone();
    anger.mood = Mood::Anger;
    let anger_pose = map_beat_to_vrm_pose(&anger);
    assert_pose_in_bounds(anger_pose);

    let mut sadness = joy.clone();
    sadness.mood = Mood::Sadness;
    let sadness_pose = map_beat_to_vrm_pose(&sadness);
    assert_pose_in_bounds(sadness_pose);

    let mut surprise = joy.clone();
    surprise.mood = Mood::Neutral;
    surprise.nv_tags = vec!["[gasp]".to_owned()];
    let surprise_pose = map_beat_to_vrm_pose(&surprise);
    assert_pose_in_bounds(surprise_pose);

    let mut jaw = joy.clone();
    jaw.mood = Mood::Neutral;
    jaw.blendshape_hint.insert("jawOpen".to_owned(), 0.85);
    jaw.blendshape_hint.insert("mouthFunnel".to_owned(), 0.6);
    jaw.blendshape_hint.insert("mouthPucker".to_owned(), 0.4);
    jaw.blendshape_hint.insert("eyeBlinkLeft".to_owned(), 0.9);
    jaw.blendshape_hint.insert("eyeBlinkRight".to_owned(), 0.9);
    let jaw_pose = map_beat_to_vrm_pose(&jaw);
    assert_pose_in_bounds(jaw_pose);

    assert!(joy_pose.happy > anger_pose.happy);
    assert!(anger_pose.angry > sadness_pose.angry);
    assert!(sadness_pose.sad > joy_pose.sad);
    assert!(surprise_pose.surprised > joy_pose.surprised);
    assert!((jaw_pose.aa - 0.85).abs() < 1e-6);
    assert!((jaw_pose.oh - 0.6).abs() < 1e-6);
    assert!((jaw_pose.ou - 0.4).abs() < 1e-6);
    assert!((jaw_pose.blink - 0.9).abs() < 1e-6);

    // Non-finite and over-range inputs still clamp cleanly.
    let mut extreme = joy.clone();
    extreme
        .blendshape_hint
        .insert("jawOpen".to_owned(), f32::NAN);
    extreme
        .blendshape_hint
        .insert("mouthSmileLeft".to_owned(), 2.5);
    extreme
        .blendshape_hint
        .insert("browDownRight".to_owned(), -0.5);
    let extreme_pose = map_beat_to_vrm_pose(&extreme);
    assert_pose_in_bounds(extreme_pose);
    assert_eq!(extreme_pose.aa, 0.0);
    assert_eq!(extreme_pose.happy, 1.0);
}
