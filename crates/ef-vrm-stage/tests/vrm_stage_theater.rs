#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_stage3d_core::{
    CameraShot, DistributionProfile, Stage3dAct, StageZone, VocalFx, map_beat_to_vrm_pose,
};
use ef_vrm_stage::{
    SpeakingState, StageActorRig, StageCameraRig, StagePlaybackMode, StageTheaterController,
    StageTheaterError, VoiceboxCueRequest, VoiceboxEndpoint, build_headless_stage_app,
    build_voicebox_cue_request, stage_zone_position,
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
      "default_stage_zone": "stage_left"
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
      "vocal_fx": "radio_comm",
      "text": "Coffee first. Crisis second."
    }
  ],
  "sound_events": []
}"#;

fn sample_act() -> Stage3dAct {
    serde_json::from_str(VALID_ACT_JSON).expect("sample act JSON should deserialize")
}

#[test]
fn headless_app_spawns_actors_updates_poses_and_completes() {
    let act = sample_act();
    let expected_narrator_pose = map_beat_to_vrm_pose(&act.beats[0]);
    let expected_stelle_pose = map_beat_to_vrm_pose(&act.beats[1]);

    let mut app = build_headless_stage_app();
    {
        let mut controller = app.world_mut().resource_mut::<StageTheaterController>();
        controller
            .load_act(act)
            .expect("valid v1.0 act should load cleanly");
        controller.play();
    }

    // Tick 1: spawns cast and advances beat 0 (narrator).
    app.update();
    let actor_count = app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(app.world())
        .count();
    assert_eq!(actor_count, 2);

    let actors: Vec<StageActorRig> = app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(app.world())
        .cloned()
        .collect();
    let narrator = actors
        .iter()
        .find(|rig| rig.actor_id == "narrator")
        .expect("narrator rig spawned");
    let stelle = actors
        .iter()
        .find(|rig| rig.actor_id == "stelle")
        .expect("stelle rig spawned");
    assert_eq!(narrator.speaking_state, SpeakingState::Speaking);
    assert_eq!(narrator.stage_zone, StageZone::OffstageNarrator);
    assert_eq!(
        narrator.world_position,
        stage_zone_position(StageZone::OffstageNarrator)
    );
    assert_eq!(narrator.vrm_pose, expected_narrator_pose);
    assert_eq!(narrator.active_vocal_fx, VocalFx::AeonResonance);
    assert_eq!(stelle.speaking_state, SpeakingState::Idle);
    assert_eq!(
        app.world().resource::<StageCameraRig>().active_shot,
        CameraShot::NarratorOverlook
    );

    // Tick 2: advances beat 1 (stelle moves from stage_left to center).
    app.update();
    let actors: Vec<StageActorRig> = app
        .world_mut()
        .query::<&StageActorRig>()
        .iter(app.world())
        .cloned()
        .collect();
    let narrator = actors
        .iter()
        .find(|rig| rig.actor_id == "narrator")
        .expect("narrator rig present");
    let stelle = actors
        .iter()
        .find(|rig| rig.actor_id == "stelle")
        .expect("stelle rig present");
    assert_eq!(narrator.speaking_state, SpeakingState::Idle);
    assert_eq!(narrator.active_vocal_fx, VocalFx::None);
    assert_eq!(stelle.speaking_state, SpeakingState::Speaking);
    assert_eq!(stelle.stage_zone, StageZone::Center);
    assert_eq!(
        stelle.world_position,
        stage_zone_position(StageZone::Center)
    );
    assert_eq!(stelle.vrm_pose, expected_stelle_pose);
    assert_eq!(stelle.active_vocal_fx, VocalFx::RadioComm);
    assert_eq!(
        app.world().resource::<StageCameraRig>().active_shot,
        CameraShot::CloseupDialogue
    );

    // Tick 3: transitions to Completed and idles all performers.
    app.update();
    let controller = app.world().resource::<StageTheaterController>();
    assert_eq!(controller.playback, StagePlaybackMode::Completed);
    assert_eq!(controller.emitted_voice_requests.len(), 2);
    assert_eq!(
        controller.emitted_voice_requests[0].synthesis_text,
        "The rails gleamed between two stubborn constellations."
    );
    assert_eq!(
        controller.emitted_voice_requests[1].synthesis_text,
        "Coffee first. Crisis second."
    );

    for rig in app.world_mut().query::<&StageActorRig>().iter(app.world()) {
        assert_eq!(rig.speaking_state, SpeakingState::Idle);
        assert_eq!(rig.active_vocal_fx, VocalFx::None);
    }
}

#[test]
fn commercial_profile_fails_closed_on_non_commercial_cast() {
    let mut act = sample_act();
    act.distribution_profile = DistributionProfile::Commercial;

    let err = build_voicebox_cue_request(&act, &act.beats[0])
        .expect_err("commercial profile must reject non-commercial cast voice");
    assert_eq!(
        err,
        StageTheaterError::CommercialVoiceBlocked {
            speaker_id: "narrator".to_owned(),
        }
    );

    let mut controller = StageTheaterController::default();
    let load_err = controller
        .load_act(act)
        .expect_err("load_act must reject commercial act with NC voices");
    assert!(matches!(load_err, StageTheaterError::ValidationFailed(_)));
}

#[test]
fn load_act_rejects_early_volume_spoiler_firewall_violation() {
    let mut act = sample_act();
    act.volume_id = "book-02".to_owned();
    let forbidden = ["nihi", "lux"].concat();
    act.beats[0].text = format!("A whisper named {forbidden} drifted past the glass.");

    let mut controller = StageTheaterController::default();
    let err = controller
        .load_act(act)
        .expect_err("early volume must fail spoiler firewall");
    match err {
        StageTheaterError::ValidationFailed(messages) => {
            assert!(
                messages
                    .iter()
                    .any(|msg| msg.to_ascii_lowercase().contains("spoiler firewall")),
                "expected spoiler firewall message, got: {messages:?}"
            );
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn loopback_voicebox_guard_accepts_only_loopback_http() {
    for allowed in [
        "http://127.0.0.1:17493",
        "http://localhost:8080",
        "http://[::1]:17493",
        "http://127.0.0.1",
        "http://localhost",
        "http://[::1]",
        "http://127.0.0.1:17493/api/speak",
    ] {
        let endpoint = VoiceboxEndpoint::parse_loopback(allowed)
            .unwrap_or_else(|err| panic!("expected `{allowed}` to be allowed, got {err}"));
        assert_eq!(endpoint.as_str(), allowed);
    }

    for rejected in [
        "https://example.com",
        "http://127.0.0.1.evil.com:17493",
        "ftp://127.0.0.1",
        "https://127.0.0.1:17493",
        "http://localhost.evil.com:8080",
        "http://127.0.0.1@evil.com:17493",
        "http://0.0.0.0:17493",
        "http://127.0.0.1:0",
        "http://127.0.0.1:99999",
        "http://[::1].evil.com:17493",
        "http://localhost\\@evil.com",
    ] {
        let err = VoiceboxEndpoint::parse_loopback(rejected)
            .expect_err(&format!("expected `{rejected}` to be rejected"));
        assert!(matches!(
            err,
            StageTheaterError::NonLoopbackVoiceboxEndpoint(_)
        ));
    }
}

#[test]
fn all_five_camera_shots_produce_distinct_deterministic_transforms() {
    let target = stage_zone_position(StageZone::Center);
    let shots = [
        CameraShot::NarratorOverlook,
        CameraShot::WideEstablish,
        CameraShot::MediumTwoShot,
        CameraShot::CloseupDialogue,
        CameraShot::DramaticPush,
    ];

    let mut seen_positions = BTreeSet::new();
    let mut rig = StageCameraRig::default();

    for shot in shots {
        rig.apply_shot(shot, target);
        let first = rig.clone();
        rig.apply_shot(shot, target);
        assert_eq!(rig, first, "camera shot transform must be deterministic");
        assert_eq!(rig.active_shot, shot);
        let key = (
            rig.position.x.to_bits(),
            rig.position.y.to_bits(),
            rig.position.z.to_bits(),
            rig.fov_deg.to_bits(),
        );
        assert!(
            seen_positions.insert(key),
            "camera shot {shot:?} collided with another shot transform"
        );
    }

    assert_eq!(seen_positions.len(), 5);
}

#[test]
fn all_five_stage_zones_map_to_distinct_positions() {
    let zones = [
        StageZone::OffstageNarrator,
        StageZone::Center,
        StageZone::StageLeft,
        StageZone::StageRight,
        StageZone::Upstage,
    ];

    let mut seen = BTreeSet::new();
    for zone in zones {
        let pos = stage_zone_position(zone);
        assert!(pos.is_finite());
        let key = (pos.x.to_bits(), pos.y.to_bits(), pos.z.to_bits());
        assert!(
            seen.insert(key),
            "stage zone {zone:?} collided with another world position"
        );
    }

    assert_eq!(seen.len(), 5);
}

#[test]
fn voicebox_cue_request_round_trips_serde_json() {
    let act = sample_act();
    let req = build_voicebox_cue_request(&act, &act.beats[0])
        .expect("non-commercial act should build cue request");

    let json = serde_json::to_string(&req).expect("serialize VoiceboxCueRequest");
    let decoded: VoiceboxCueRequest =
        serde_json::from_str(&json).expect("deserialize VoiceboxCueRequest");
    assert_eq!(decoded, req);
}

#[test]
fn stage_theater_emits_animation_beat_events_and_stats() {
    use bevy::prelude::Messages;
    use ef_vrm_stage::{StageAnimationBeatEvent, StagePlaybackStats};

    let mut app = build_headless_stage_app();
    {
        let mut controller = app.world_mut().resource_mut::<StageTheaterController>();
        controller.load_act(sample_act()).expect("valid act");
        controller.play();
    }

    app.update();
    app.update();

    let stats = app.world().resource::<StagePlaybackStats>();
    assert_eq!(stats.total_ticks, 2);
    assert_eq!(stats.total_beats_advanced, 2);
    assert_eq!(stats.last_cue_id.as_deref(), Some("b1-a1-0002"));

    let messages = app.world().resource::<Messages<StageAnimationBeatEvent>>();
    let mut cursor = messages.get_cursor();
    let events: Vec<_> = cursor.read(messages).collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].actor_id, "narrator");
    assert_eq!(events[1].actor_id, "stelle");
}

#[cfg(feature = "vrm-animation")]
#[test]
fn vrm_animation_plugin_binds_animation_player_and_transform() {
    use ef_vrm_stage::StageActorAnimationDriver;

    let mut app = build_headless_stage_app();
    {
        let mut controller = app.world_mut().resource_mut::<StageTheaterController>();
        controller.load_act(sample_act()).expect("valid act");
        controller.play();
    }

    app.update();

    let mut q = app.world_mut().query::<(
        &StageActorRig,
        &StageActorAnimationDriver,
        &bevy::animation::AnimationPlayer,
        &bevy::transform::components::Transform,
    )>();
    let actors: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(actors.len(), 2);

    let (narrator_rig, narrator_drv, _, narrator_tf) = actors
        .iter()
        .find(|(rig, _, _, _)| rig.actor_id == "narrator")
        .expect("narrator bound");
    assert!(narrator_drv.animation_player_attached);
    assert!(narrator_drv.active_clip_name.starts_with("speak_"));
    assert_eq!(narrator_tf.translation, narrator_rig.world_position);
}

#[test]
fn deterministic_snapshot_and_ascii_safe_stage_outputs() {
    let act = sample_act();
    let req1 = build_voicebox_cue_request(&act, &act.beats[0]).expect("cue request 1");
    let req2 = build_voicebox_cue_request(&act, &act.beats[0]).expect("cue request 2");
    assert_eq!(req1, req2);

    let req_json1 = serde_json::to_string(&req1).expect("serialize cue 1");
    let req_json2 = serde_json::to_string(&req2).expect("serialize cue 2");
    assert_eq!(req_json1, req_json2);
    assert!(
        req_json1.is_ascii(),
        "voicebox cue request JSON must be strictly ASCII"
    );

    let err_commercial = StageTheaterError::CommercialVoiceBlocked {
        speaker_id: "narrator".to_owned(),
    };
    let err_loopback =
        StageTheaterError::NonLoopbackVoiceboxEndpoint("http://evil.example".to_owned());
    assert!(err_commercial.to_string().is_ascii());
    assert!(err_loopback.to_string().is_ascii());

    let mut app_a = build_headless_stage_app();
    let mut app_b = build_headless_stage_app();
    for app in [&mut app_a, &mut app_b] {
        let mut ctrl = app.world_mut().resource_mut::<StageTheaterController>();
        ctrl.load_act(sample_act()).expect("valid act");
        ctrl.play();
        app.update();
    }
    let stats_a =
        serde_json::to_string(app_a.world().resource::<ef_vrm_stage::StagePlaybackStats>())
            .expect("serialize stats a");
    let stats_b =
        serde_json::to_string(app_b.world().resource::<ef_vrm_stage::StagePlaybackStats>())
            .expect("serialize stats b");
    assert_eq!(stats_a, stats_b);
    assert!(
        stats_a.is_ascii(),
        "stage stats JSON must be strictly ASCII"
    );

    let cam_a = app_a.world().resource::<StageCameraRig>();
    let cam_b = app_b.world().resource::<StageCameraRig>();
    assert_eq!(cam_a, cam_b);
    let cam_dbg = format!("{cam_a:?}");
    assert!(
        cam_dbg.is_ascii(),
        "stage camera debug must be strictly ASCII"
    );
}
