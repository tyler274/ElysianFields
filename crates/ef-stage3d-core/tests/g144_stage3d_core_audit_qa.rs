#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-stage3d-core` covering extended Spoiler Firewall
//! obfuscation checks, asset path double-encoding/bidi rejection, and timeline/stem bounds.

use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, Stage3dAct, Stage3dValidationError, StageCueWindow,
    StageZone, StemPolyphonyState, VocalFx, VoiceBaseline, check_spoiler_firewall, validate_act,
    validate_cue_timeline_slice,
};

fn minimal_early_act(avatar_path: Option<String>, text: String) -> Stage3dAct {
    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: "book-01".to_owned(),
        book_title: "Book One".to_owned(),
        act_number: 1,
        act_title: "Act One".to_owned(),
        narrator_persona: "aeon_aha".to_owned(),
        narrator_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
        distribution_profile: DistributionProfile::Commercial,
        cast: vec![CastEntry {
            id: "narrator".to_owned(),
            voice_id: "00613a3b-6460-4b4c-81df-13b06418310e".to_owned(),
            voicebox_zip: None,
            avatar_path,
            baseline: VoiceBaseline::Measured,
            style: "wry".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::OffstageNarrator,
        }],
        scenes: vec![SceneEntry {
            scene_id: "sc-01".to_owned(),
            chapter_id: "ch-01".to_owned(),
            title: "Scene".to_owned(),
            pov: "stelle".to_owned(),
            location: "station".to_owned(),
            lighting_mood: "cool_slate".to_owned(),
            participants: vec!["narrator".to_owned()],
        }],
        beats: vec![BeatEntry {
            audio_cue_id: "cue-0001".to_owned(),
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
            intensity: 0,
            pace: Pace::Normal,
            pause_ms: 250,
            nv_tags: Vec::new(),
            facial_expression: "neutral_calm".to_owned(),
            blendshape_hint: Default::default(),
            vocal_fx: VocalFx::None,
            text,
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        }],
        sound_events: Vec::new(),
    }
}

#[test]
fn firewall_and_path_validator_block_invisible_rlm_and_double_encoding() {
    let base = concat!("nihi", "lux");
    let rlm_reversed: String = std::iter::once('\u{200F}')
        .chain(base.chars().rev())
        .collect();
    let act_spoiler = minimal_early_act(None, format!("echo {rlm_reversed} here"));
    assert!(check_spoiler_firewall(&act_spoiler).is_err());

    let act_mongolian =
        minimal_early_act(None, format!("{}\u{180E}{}\u{2062}{}", "ni", "hi", "lux"));
    assert!(check_spoiler_firewall(&act_mongolian).is_err());

    let act_bad_path = minimal_early_act(
        Some("assets/%252e%252e/secret.png".to_owned()),
        "ok".to_owned(),
    );
    let errs = validate_act(&act_bad_path).expect_err("double-encoded path rejected");
    assert!(
        errs.iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidAssetPath { .. }))
    );

    let act_bidi_path =
        minimal_early_act(Some("assets/\u{202E}bad.png".to_owned()), "ok".to_owned());
    let errs_bidi = validate_act(&act_bidi_path).expect_err("bidi path rejected");
    assert!(
        errs_bidi
            .iter()
            .any(|e| matches!(e, Stage3dValidationError::InvalidAssetPath { .. }))
    );
}

#[test]
fn stage_timeline_and_stem_polyphony_bounds_enforce_monotonicity() {
    let ok = [
        StageCueWindow {
            start_ms: 0,
            end_ms: 100,
        },
        StageCueWindow {
            start_ms: 100,
            end_ms: 250,
        },
    ];
    assert_eq!(validate_cue_timeline_slice(&ok), Ok(2));
    let bad = [
        StageCueWindow {
            start_ms: 100,
            end_ms: 250,
        },
        StageCueWindow {
            start_ms: 50,
            end_ms: 200,
        },
    ];
    assert!(validate_cue_timeline_slice(&bad).is_err());

    let s = StemPolyphonyState::new(1);
    assert!(s.release_one_checked().is_err());
    let full = s.acquire_one_checked().expect("acquire");
    assert!(full.acquire_one_checked().is_err());
}
