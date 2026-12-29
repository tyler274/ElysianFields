#![forbid(unsafe_code)]
//! Integration QA tests for 3D VRM stage lighting pools, camera choreography
//! bounds, stage actor rig blocking safety, and loopback-only Voicebox gates.

use bevy::prelude::Vec3;
use ef_stage3d_core::{CameraShot, DistributionProfile, Stage3dAct, StageZone, VocalFx};
use ef_vrm_stage::{
    DEFAULT_STAGE_LIGHT_CAP, MAX_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_FOV_DDEG,
    MAX_STAGE_LIGHTS, MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, SpeakingState,
    StageActorRig, StageBoundsError, StageCameraParams, StageCameraRig, StageLightPoolState,
    StageTheaterError, VoiceboxEndpoint, build_voicebox_cue_request,
    clamp_stage_camera_params_pure, clamp_stage_light_cap_pure, stage_zone_position,
    validate_stage_camera_params_pure,
};

const COMMERCIAL_GUARD_ACT_JSON: &str = r#"{
  "schema_version": "1.0",
  "volume_id": "book-01",
  "book_title": "Astral Overture",
  "act_number": 1,
  "act_title": "Stage Guard Check",
  "narrator_persona": "aeon_aha",
  "narrator_voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
  "distribution_profile": "commercial",
  "cast": [
    {
      "id": "narrator",
      "voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
      "voicebox_zip": "voices/narrator.zip",
      "avatar_path": "avatars/narrator.vrm",
      "baseline": "measured",
      "style": "wry storyteller",
      "non_commercial_only": false,
      "default_stage_zone": "offstage_narrator"
    },
    {
      "id": "cloned_guest",
      "voice_id": "cloned-voice-999",
      "voicebox_zip": "voices/guest.zip",
      "avatar_path": "avatars/guest.vrm",
      "baseline": "low",
      "style": "dry",
      "non_commercial_only": true,
      "default_stage_zone": "center"
    }
  ],
  "scenes": [
    {
      "scene_id": "sc-01",
      "chapter_id": "ch-01",
      "title": "Rehearsal",
      "pov": "narrator",
      "location": "Parlor Car",
      "lighting_mood": "starlight_cool",
      "participants": ["narrator", "cloned_guest"]
    }
  ],
  "beats": [
    {
      "audio_cue_id": "cue-01",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "speaker": "narrator",
      "is_frame_narrator": true,
      "kind": "narration",
      "stage_zone": "offstage_narrator",
      "stereo_pan": 0.0,
      "camera_shot": "wide_establish",
      "lighting_mood": "starlight_cool",
      "mood": "relief",
      "intensity": 1,
      "pace": "normal",
      "pause_ms": 200,
      "nv_tags": [],
      "facial_expression": "calm_smile",
      "blendshape_hint": {},
      "vocal_fx": "none",
      "text": "The stage lights warmed.",
      "omnivoice_performance_text": "The stage lights warmed.",
      "qwen_performance_text": "The stage lights warmed.",
      "qwen_instruct": "measured"
    },
    {
      "audio_cue_id": "cue-02",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "speaker": "cloned_guest",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "center",
      "stereo_pan": 0.0,
      "camera_shot": "closeup_dialogue",
      "lighting_mood": "warm_lamp",
      "mood": "joy",
      "intensity": 1,
      "pace": "normal",
      "pause_ms": 200,
      "nv_tags": [],
      "facial_expression": "neutral",
      "blendshape_hint": {},
      "vocal_fx": "none",
      "text": "Blocked in commercial mode.",
      "omnivoice_performance_text": "Blocked in commercial mode.",
      "qwen_performance_text": "Blocked in commercial mode.",
      "qwen_instruct": "dry"
    }
  ]
}"#;

#[test]
fn stage_camera_choreography_and_bounds_stay_finite_and_clamped() {
    let mut rig = StageCameraRig::default();
    let target = Vec3::new(0.0, 0.0, 0.0);
    let shots = [
        CameraShot::NarratorOverlook,
        CameraShot::WideEstablish,
        CameraShot::MediumTwoShot,
        CameraShot::CloseupDialogue,
        CameraShot::DramaticPush,
    ];

    for shot in shots {
        rig.apply_shot(shot, target);
        assert_eq!(rig.active_shot, shot);
        assert!(rig.position.is_finite());
        assert!(rig.look_at.is_finite());
        assert!(rig.fov_deg.is_finite());

        let dist_mm = (rig.position.distance(target) * 1000.0).round() as u32;
        let fov_ddeg = (rig.fov_deg * 10.0).round() as u32;
        let params = StageCameraParams {
            distance_mm: dist_mm,
            fov_ddeg,
        };
        assert_eq!(
            validate_stage_camera_params_pure(params),
            Ok(params),
            "shot {shot:?} produced out-of-bounds camera params: {params:?}"
        );
    }

    let clamped = clamp_stage_camera_params_pure(StageCameraParams {
        distance_mm: 0,
        fov_ddeg: u32::MAX,
    });
    assert_eq!(clamped.distance_mm, MIN_STAGE_CAMERA_DISTANCE_MM);
    assert_eq!(clamped.fov_ddeg, MAX_STAGE_CAMERA_FOV_DDEG);
    assert_eq!(clamp_stage_camera_params_pure(clamped), clamped);

    let hi = clamp_stage_camera_params_pure(StageCameraParams {
        distance_mm: u32::MAX,
        fov_ddeg: 0,
    });
    assert_eq!(hi.distance_mm, MAX_STAGE_CAMERA_DISTANCE_MM);
    assert_eq!(hi.fov_ddeg, MIN_STAGE_CAMERA_FOV_DDEG);
}

#[test]
fn stage_light_pool_acquisition_release_and_saturation_safety() {
    for (raw_cap, expected_cap) in [
        (0, 1),
        (1, 1),
        (DEFAULT_STAGE_LIGHT_CAP, DEFAULT_STAGE_LIGHT_CAP),
        (MAX_STAGE_LIGHTS, MAX_STAGE_LIGHTS),
        (u32::MAX, MAX_STAGE_LIGHTS),
    ] {
        assert_eq!(clamp_stage_light_cap_pure(raw_cap), expected_cap);
        let mut pool = StageLightPoolState::new(raw_cap);
        assert_eq!(pool.light_cap, expected_cap);
        assert_eq!(pool.active_lights, 0);
        assert_eq!(
            pool.release_one_pure(),
            Err(StageBoundsError::StageLightReleaseUnderflow)
        );
        for _ in 0..expected_cap {
            pool = pool.acquire_one_pure().expect("slot within cap");
        }
        assert_eq!(pool.active_lights, expected_cap);
        assert_eq!(
            pool.acquire_one_pure(),
            Err(StageBoundsError::StageLightCapExceeded {
                active: expected_cap,
                cap: expected_cap,
            })
        );
        for _ in 0..expected_cap {
            pool = pool.release_one_pure().expect("slot release valid");
        }
        assert_eq!(pool.active_lights, 0);
    }
}

#[test]
fn stage_actor_rig_zones_and_loopback_voicebox_safety() {
    let zones = [
        StageZone::OffstageNarrator,
        StageZone::Center,
        StageZone::StageLeft,
        StageZone::StageRight,
        StageZone::Upstage,
    ];
    let positions: Vec<Vec3> = zones.iter().copied().map(stage_zone_position).collect();
    for (i, pos_a) in positions.iter().enumerate() {
        assert!(pos_a.is_finite());
        for pos_b in positions.iter().skip(i + 1) {
            assert_ne!(pos_a, pos_b, "stage zones must map to distinct coordinates");
        }
    }

    let actor = StageActorRig::new("stelle", StageZone::Center);
    assert_eq!(actor.speaking_state, SpeakingState::Idle);
    assert_eq!(actor.active_vocal_fx, VocalFx::None);
    assert_eq!(actor.world_position, stage_zone_position(StageZone::Center));

    // Loopback-only Voicebox endpoints allowed; remote/unsafe schemes rejected.
    for good in [
        "http://127.0.0.1:8080",
        "http://localhost:9000/v1",
        "http://[::1]:7777",
    ] {
        assert!(
            VoiceboxEndpoint::parse_loopback(good).is_ok(),
            "loopback endpoint rejected: {good}"
        );
    }
    for bad in [
        "https://127.0.0.1:8080",
        "http://example.com:8080",
        "http://localhost.evil.com:8080",
        "http://user@127.0.0.1:8080",
        "http://127.0.0.1:0",
        "http://127.0.0.1\\evil",
        "",
    ] {
        assert!(
            matches!(
                VoiceboxEndpoint::parse_loopback(bad),
                Err(StageTheaterError::NonLoopbackVoiceboxEndpoint(_))
            ),
            "unsafe endpoint accepted: {bad}"
        );
    }

    // Commercial licensing gate allows cleared narrator and blocks cloned voice.
    let act: Stage3dAct =
        serde_json::from_str(COMMERCIAL_GUARD_ACT_JSON).expect("valid commercial test act");
    assert_eq!(act.distribution_profile, DistributionProfile::Commercial);
    let ok_cue = build_voicebox_cue_request(&act, &act.beats[0]).expect("narrator cue allowed");
    assert_eq!(ok_cue.speaker, "narrator");
    assert_eq!(
        build_voicebox_cue_request(&act, &act.beats[1]),
        Err(StageTheaterError::CommercialVoiceBlocked {
            speaker_id: "cloned_guest".to_owned(),
        })
    );
}
