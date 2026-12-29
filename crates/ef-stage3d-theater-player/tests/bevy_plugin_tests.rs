#![cfg(feature = "bevy-plugin")]

use std::collections::BTreeMap;

use bevy::animation::AnimationPlayer;
use bevy::app::App;
use ef_audio_director::CANONICAL_NARRATOR_FALLBACK_ID;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, Mood, Pace, STAGE3D_SCHEMA_VERSION, SceneEntry,
    SoundCueType, SoundEvent, StageZone, VocalFx, VoiceBaseline,
};
use ef_stage3d_theater_player::{
    DistributionProfile, LoadTheaterActMessage, PlaybackSpeedMode, SetTheaterSpeedMessage,
    Stage3dAct, Stage3dTheaterBevyPlugin, Stage3dTheaterConfig, Stage3dTheaterResource,
    TheaterActorGltfDriver, WorldAlbum, default_theater_gltf_scene_label,
};

fn sample_act() -> Stage3dAct {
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
    ];

    let scenes = vec![SceneEntry {
        scene_id: "sc-01".to_owned(),
        chapter_id: "ch-01".to_owned(),
        title: "Station Concourse".to_owned(),
        pov: "stelle".to_owned(),
        location: "Observation Deck".to_owned(),
        lighting_mood: "cool_slate".to_owned(),
        participants: vec!["narrator".to_owned(), "stelle".to_owned()],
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
            pause_ms: 150,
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
            camera_shot: CameraShot::CloseupDialogue,
            lighting_mood: "cool_slate".to_owned(),
            mood: Mood::Joy,
            intensity: 1,
            pace: Pace::Normal,
            pause_ms: 0,
            nv_tags: Vec::new(),
            facial_expression: "amused".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: "Did someone leave the kettle humming?".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
    ];

    let sound_events = vec![SoundEvent {
        audio_cue_id: Some("b-01".to_owned()),
        chapter_id: Some("ch-01".to_owned()),
        scene_id: Some("sc-01".to_owned()),
        cue_type: SoundCueType::BossPhase,
        track_id: Some("ost.hss.boss_phase_two_transition".to_owned()),
        phase: Some(2),
        detail: Some("Cue sting".to_owned()),
    }];

    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: "book-01".to_owned(),
        book_title: "Station Prelude".to_owned(),
        act_number: 1,
        act_title: "Act One".to_owned(),
        narrator_persona: "aeon_frame_narrator".to_owned(),
        narrator_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
        distribution_profile: DistributionProfile::NonCommercial,
        cast,
        scenes,
        beats,
        sound_events,
    }
}

#[test]
fn headless_plugin_loads_act_switches_speed_and_syncs_actor_driver() {
    let mut app = App::new();
    app.insert_resource(Stage3dTheaterConfig {
        fixed_step_ms: Some(100),
        playing: true,
    });
    app.add_plugins(Stage3dTheaterBevyPlugin);

    let stelle = app
        .world_mut()
        .spawn((
            TheaterActorGltfDriver::new("stelle"),
            AnimationPlayer::default(),
        ))
        .id();

    app.world_mut().write_message(LoadTheaterActMessage {
        act: sample_act(),
        world_album: WorldAlbum::Hss,
    });
    app.world_mut()
        .write_message(SetTheaterSpeedMessage(PlaybackSpeedMode::SkipInstant));
    app.update();

    let theater = app.world().resource::<Stage3dTheaterResource>();
    assert!(theater.last_error.is_none());
    assert_eq!(theater.player.act_count(), 1);
    assert_eq!(theater.emitted_frames, 2);
    assert!(theater.last_frame.is_some());

    let driver = app
        .world()
        .entity(stelle)
        .get::<TheaterActorGltfDriver>()
        .expect("actor driver");
    assert!(driver.animation_player_attached);
    assert_eq!(driver.gltf_scene_label, default_theater_gltf_scene_label());
    assert!(driver.speaking);
    assert_eq!(driver.active_expression, "happy");
}
