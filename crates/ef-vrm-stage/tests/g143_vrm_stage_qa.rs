//! Regression QA suite for `ef-vrm-stage` covering blendshape clamping,
//! loopback Voicebox edge cases, commercial IP/voice gating, and controller lifecycle.

#![forbid(unsafe_code)]

use ef_stage3d_core::{DistributionProfile, Stage3dAct, map_beat_to_vrm_pose};
use ef_vrm_stage::{
    DEFAULT_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_FOV_DDEG,
    MAX_STAGE_LIGHTS, MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, StageBoundsError,
    StagePlaybackMode, StageTheaterController, StageTheaterError, VoiceboxEndpoint,
    build_headless_stage_app, build_voicebox_cue_request, clamp_active_stage_lights_pure,
    clamp_stage_camera_distance_mm_pure, clamp_stage_camera_fov_ddeg_pure,
    clamp_stage_light_cap_pure, validate_active_stage_lights_pure,
};

const SAMPLE_ACT_JSON: &str = r#"{
  "schema_version": "1.0",
  "volume_id": "book-01",
  "book_title": "Astral Overture",
  "act_number": 1,
  "act_title": "Station Echo",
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
      "style": "wry storyteller",
      "non_commercial_only": true,
      "default_stage_zone": "offstage_narrator"
    },
    {
      "id": "stelle",
      "voice_id": "stelle-voice-002",
      "voicebox_zip": "voices/stelle.zip",
      "avatar_path": "avatars/stelle.vrm",
      "baseline": "low",
      "style": "deadpan",
      "non_commercial_only": false,
      "default_stage_zone": "center"
    }
  ],
  "scenes": [
    {
      "scene_id": "sc-01-01",
      "chapter_id": "ch-01",
      "title": "Concourse",
      "pov": "stelle",
      "location": "Platform Seven",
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
      "mood": "joy",
      "intensity": 2,
      "pace": "normal",
      "pause_ms": 200,
      "nv_tags": ["[laugh]", "[gasp]", "[blink]"],
      "facial_expression": "bright",
      "blendshape_hint": {
        "mouthSmileLeft": 0.5,
        "mouthSmileRight": 0.5,
        "jawOpen": 0.25,
        "eyeBlinkLeft": 0.2,
        "eyeBlinkRight": 0.2
      },
      "vocal_fx": "aeon_resonance",
      "text": "Fallback line.",
      "omnivoice_performance_text": "Omni line.",
      "qwen_performance_text": "   "
    },
    {
      "audio_cue_id": "b1-a1-0002",
      "chapter_id": "ch-01",
      "scene_id": "sc-01-01",
      "speaker": "stelle",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "center",
      "stereo_pan": 0.0,
      "camera_shot": "closeup_dialogue",
      "lighting_mood": "warm_lamp",
      "mood": "neutral",
      "intensity": 0,
      "pace": "fast",
      "pause_ms": 100,
      "nv_tags": [],
      "facial_expression": "calm",
      "blendshape_hint": {},
      "vocal_fx": "none",
      "text": "Plain text fallback.",
      "omnivoice_performance_text": "  "
    }
  ],
  "sound_events": []
}"#;

fn sample_act() -> Stage3dAct {
    serde_json::from_str(SAMPLE_ACT_JSON).expect("sample act JSON should deserialize")
}

#[test]
fn stage_actor_rig_blendshape_and_pose_mapping_bounds() {
    let mut act = sample_act();
    let beat = &mut act.beats[0];
    beat.blendshape_hint
        .insert("mouthSmileLeft".to_owned(), 9.5);
    beat.blendshape_hint
        .insert("mouthSmileRight".to_owned(), -3.0);
    beat.blendshape_hint.insert("jawOpen".to_owned(), 2.5);
    beat.blendshape_hint.insert("eyeBlinkLeft".to_owned(), 4.0);
    beat.blendshape_hint.insert("eyeBlinkRight".to_owned(), 1.5);
    beat.blendshape_hint
        .insert("browDownLeft".to_owned(), f32::NAN);
    beat.blendshape_hint
        .insert("browDownRight".to_owned(), f32::INFINITY);
    beat.blendshape_hint
        .insert("mouthFunnel".to_owned(), f32::NEG_INFINITY);
    beat.blendshape_hint
        .insert("mouthPucker".to_owned(), f32::NAN);

    let pose = map_beat_to_vrm_pose(beat);
    let unit_channels = [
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
    ];
    for weight in unit_channels {
        assert!(weight.is_finite() && (0.0..=1.0).contains(&weight));
    }
    assert!(pose.head_nod_deg.is_finite() && (-15.0..=15.0).contains(&pose.head_nod_deg));
    assert!(pose.head_tilt_deg.is_finite() && (-15.0..=15.0).contains(&pose.head_tilt_deg));
    assert_eq!(pose.angry, 0.0);
    assert_eq!(pose.happy, 1.0);
    assert_eq!(pose.blink, 1.0);
}

#[test]
fn voicebox_endpoint_case_ipv6_multiport_and_commercial_gate_edge_cases() {
    let ok_local =
        VoiceboxEndpoint::parse_loopback("http://LOCALHOST:8080").expect("uppercase localhost");
    assert_eq!(ok_local.port(), Some(8080));

    let ok_ipv6 =
        VoiceboxEndpoint::parse_loopback("http://[::1]:17493/api").expect("ipv6 loopback");
    assert_eq!(ok_ipv6.host(), "[::1]");
    assert_eq!(ok_ipv6.port(), Some(17493));

    for rejected in [
        "http://127.0.0.1:+80",
        "http://localhost:8080:9090",
        "http://[::1]evil",
        "http://[::1]:0",
        "http://[::1]:65536",
        "HTTP://127.0.0.1:8080",
        "http://",
        "http://localhost:",
        "http://[::1]:",
    ] {
        let err = VoiceboxEndpoint::parse_loopback(rejected)
            .expect_err(&format!("expected `{rejected}` to be rejected"));
        assert!(matches!(
            err,
            StageTheaterError::NonLoopbackVoiceboxEndpoint(_)
        ));
    }

    let mut act = sample_act();
    // Whitespace-only qwen override falls through to omnivoice; whitespace-only
    // omnivoice falls through to raw beat text.
    let req0 = build_voicebox_cue_request(&act, &act.beats[0]).expect("narrator cue");
    assert_eq!(req0.synthesis_text, "Omni line.");
    let req1 = build_voicebox_cue_request(&act, &act.beats[1]).expect("stelle cue");
    assert_eq!(req1.synthesis_text, "Plain text fallback.");

    let mut unknown = act.beats[1].clone();
    unknown.speaker = "missing_cast_member".to_owned();
    assert_eq!(
        build_voicebox_cue_request(&act, &unknown),
        Err(StageTheaterError::UnknownSpeaker(
            "missing_cast_member".to_owned()
        ))
    );

    act.distribution_profile = DistributionProfile::Commercial;
    assert_eq!(
        build_voicebox_cue_request(&act, &act.beats[0]),
        Err(StageTheaterError::CommercialVoiceBlocked {
            speaker_id: "narrator".to_owned()
        })
    );
    let commercial_ok = build_voicebox_cue_request(&act, &act.beats[1])
        .expect("commercial-safe cast voice must succeed");
    assert_eq!(
        commercial_ok.distribution_profile,
        DistributionProfile::Commercial
    );
}

#[test]
fn stage_camera_light_pool_and_controller_lifecycle_edge_cases() {
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(0),
        MIN_STAGE_CAMERA_DISTANCE_MM
    );
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(DEFAULT_STAGE_CAMERA_DISTANCE_MM),
        DEFAULT_STAGE_CAMERA_DISTANCE_MM
    );
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(u32::MAX),
        MAX_STAGE_CAMERA_DISTANCE_MM
    );
    assert_eq!(
        clamp_stage_camera_fov_ddeg_pure(0),
        MIN_STAGE_CAMERA_FOV_DDEG
    );
    assert_eq!(
        clamp_stage_camera_fov_ddeg_pure(u32::MAX),
        MAX_STAGE_CAMERA_FOV_DDEG
    );
    assert_eq!(clamp_stage_light_cap_pure(0), 1);
    assert_eq!(clamp_stage_light_cap_pure(u32::MAX), MAX_STAGE_LIGHTS);
    assert_eq!(clamp_active_stage_lights_pure(u32::MAX, 0), 1);
    assert!(matches!(
        validate_active_stage_lights_pure(2, 0),
        Err(StageBoundsError::StageLightCapExceeded { active: 2, cap: 1 })
    ));

    let mut empty = StageTheaterController::default();
    assert_eq!(empty.step_beat(), Err(StageTheaterError::NoActiveAct));

    let mut app = build_headless_stage_app();
    {
        let mut ctrl = app.world_mut().resource_mut::<StageTheaterController>();
        ctrl.load_act(sample_act()).expect("load valid act");
        ctrl.play();
    }
    app.update();
    assert_eq!(
        app.world().resource::<StageTheaterController>().beat_index,
        1
    );

    app.world_mut()
        .resource_mut::<StageTheaterController>()
        .pause();
    app.update();
    let ctrl = app.world().resource::<StageTheaterController>();
    assert_eq!(ctrl.playback, StagePlaybackMode::Paused);
    assert_eq!(ctrl.beat_index, 1);

    app.world_mut()
        .resource_mut::<StageTheaterController>()
        .play();
    app.update();
    app.update();
    let ctrl = app.world().resource::<StageTheaterController>();
    assert_eq!(ctrl.playback, StagePlaybackMode::Completed);
    app.world_mut()
        .resource_mut::<StageTheaterController>()
        .play();
    assert_eq!(
        app.world().resource::<StageTheaterController>().playback,
        StagePlaybackMode::Completed
    );
}
