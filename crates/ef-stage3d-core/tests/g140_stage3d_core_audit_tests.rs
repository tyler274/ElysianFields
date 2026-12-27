#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, SoundCueType, SoundEvent, Stage3dAct,
    Stage3dValidationError, StageZone, VocalFx, VoiceBaseline, check_spoiler_firewall,
    validate_act,
};

fn sample_act() -> Stage3dAct {
    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: "book-01".to_owned(),
        book_title: "Astral Overture".to_owned(),
        act_number: 1,
        act_title: "Parlor Car".to_owned(),
        narrator_persona: "aeon_aha".to_owned(),
        narrator_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
        distribution_profile: DistributionProfile::Commercial,
        cast: vec![CastEntry {
            id: "narrator".to_owned(),
            voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
            voicebox_zip: Some("audio/narrator.zip".to_owned()),
            avatar_path: Some("art/narrator.vrm".to_owned()),
            baseline: VoiceBaseline::Measured,
            style: "wry".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::OffstageNarrator,
        }],
        scenes: vec![SceneEntry {
            scene_id: "sc-01".to_owned(),
            chapter_id: "ch-01".to_owned(),
            title: "Opening".to_owned(),
            pov: "narrator".to_owned(),
            location: "Express Car".to_owned(),
            lighting_mood: "cool".to_owned(),
            participants: vec!["narrator".to_owned()],
        }],
        beats: vec![BeatEntry {
            audio_cue_id: "b1-01".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01".to_owned(),
            speaker: "narrator".to_owned(),
            is_frame_narrator: true,
            kind: BeatKind::Narration,
            stage_zone: StageZone::OffstageNarrator,
            stereo_pan: 0.0,
            camera_shot: CameraShot::NarratorOverlook,
            lighting_mood: "cool".to_owned(),
            mood: Mood::Neutral,
            intensity: 1,
            pace: Pace::Normal,
            pause_ms: 200,
            nv_tags: Vec::new(),
            facial_expression: "neutral".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: "The stars waited.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        }],
        sound_events: vec![SoundEvent {
            audio_cue_id: None,
            chapter_id: None,
            scene_id: None,
            cue_type: SoundCueType::Amb,
            track_id: None,
            phase: None,
            detail: Some("soft hum".to_owned()),
        }],
    }
}

#[test]
fn spoiler_firewall_blocks_obfuscated_and_metadata_leaks() {
    let gated = concat!("ni", "hi", "lux");

    let mut trimmed = sample_act();
    trimmed.volume_id = "  book-01  ".to_owned();
    trimmed.beats[0].text = "ni\u{200B}hi\u{202E}lux".to_owned();
    assert!(check_spoiler_firewall(&trimmed).is_err());

    let mut persona_leak = sample_act();
    persona_leak.narrator_persona = format!("aeon_{gated}");
    assert!(check_spoiler_firewall(&persona_leak).is_err());

    let mut loc_leak = sample_act();
    loc_leak.scenes[0].location = format!("Hall of {gated}");
    assert!(check_spoiler_firewall(&loc_leak).is_err());

    let mut instruct_leak = sample_act();
    instruct_leak.beats[0].qwen_instruct = Some(format!("whisper {gated}"));
    assert!(check_spoiler_firewall(&instruct_leak).is_err());

    let mut sound_leak = sample_act();
    sound_leak.sound_events[0].detail = Some(format!("sting {gated}"));
    assert!(check_spoiler_firewall(&sound_leak).is_err());
}

#[test]
fn validate_act_rejects_encoded_traversal_schemes_and_control_chars() {
    for bad_path in [
        "audio/%2e%2e/secret.zip",
        "audio/%2Fsecret.zip",
        "audio/%5csecret.zip",
        "https://example.com/voice.zip",
        "audio/bad\nname.zip",
    ] {
        let mut act = sample_act();
        act.cast[0].voicebox_zip = Some(bad_path.to_owned());
        let errs = validate_act(&act).expect_err("bad path must be rejected");
        assert!(
            errs.iter()
                .any(|e| matches!(e, Stage3dValidationError::InvalidAssetPath { .. })),
            "expected InvalidAssetPath for {bad_path:?}, got {errs:?}"
        );
    }

    assert!(validate_act(&sample_act()).is_ok());
}
