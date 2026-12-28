#![forbid(unsafe_code)]

//! G141 QA verifying Stage3D cue timeline monotonicity, stem polyphony caps,
//! VRM expression pose determinism, and extreme blendshape sanitization.

use std::collections::BTreeMap;

use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, MAX_ACTIVE_STEMS, MAX_STEM_GAIN_BPS, MIN_ACTIVE_STEM_CAP,
    Mood, Pace, StageCueWindow, StageTimelineBoundsError, StageZone, StemPolyphonyState, VocalFx,
    clamp_active_stem_cap_pure, clamp_stem_gain_bps_pure, map_beat_to_vrm_pose,
    validate_cue_pair_monotonic_pure, validate_cue_timeline_slice, validate_cue_window_pure,
};

#[test]
fn cue_timeline_monotonic_ordering_and_stem_polyphony_fail_closed() {
    assert_eq!(validate_cue_timeline_slice(&[]), Ok(0));
    let exact = [
        StageCueWindow {
            start_ms: 0,
            end_ms: 500,
        },
        StageCueWindow {
            start_ms: 500,
            end_ms: 1_200,
        },
        StageCueWindow {
            start_ms: u64::MAX,
            end_ms: u64::MAX,
        },
    ];
    assert_eq!(validate_cue_timeline_slice(&exact), Ok(3));
    assert_eq!(validate_cue_window_pure(exact[2]), Ok(0));

    assert_eq!(
        validate_cue_window_pure(StageCueWindow {
            start_ms: 100,
            end_ms: 99,
        }),
        Err(StageTimelineBoundsError::InvertedCueWindow {
            start_ms: 100,
            end_ms: 99,
        })
    );
    assert_eq!(
        validate_cue_pair_monotonic_pure(
            StageCueWindow {
                start_ms: 500,
                end_ms: 600,
            },
            StageCueWindow {
                start_ms: 499,
                end_ms: 700,
            },
        ),
        Err(StageTimelineBoundsError::NonMonotonicCueStart {
            prev_start_ms: 500,
            next_start_ms: 499,
        })
    );

    assert_eq!(clamp_stem_gain_bps_pure(u16::MAX), MAX_STEM_GAIN_BPS);
    assert_eq!(clamp_active_stem_cap_pure(0), MIN_ACTIVE_STEM_CAP);
    assert_eq!(clamp_active_stem_cap_pure(u16::MAX), MAX_ACTIVE_STEMS);

    let mut poly = StemPolyphonyState::new(u16::MAX);
    assert_eq!(
        poly.release_one_checked(),
        Err(StageTimelineBoundsError::StemReleaseUnderflow)
    );
    for expected in 1..=MAX_ACTIVE_STEMS {
        poly = poly.acquire_one_checked().expect("stem slot available");
        assert_eq!(poly.active, expected);
    }
    assert_eq!(
        poly.acquire_one_checked(),
        Err(StageTimelineBoundsError::StemPolyphonyExceeded {
            active: MAX_ACTIVE_STEMS,
            cap: MAX_ACTIVE_STEMS,
        })
    );
}

#[test]
fn vrm_expression_pose_mapping_sanitizes_extreme_hints_deterministically() {
    let mut blendshape_hint = BTreeMap::new();
    blendshape_hint.insert("mouthSmileLeft".to_owned(), f32::NAN);
    blendshape_hint.insert("eyeBlinkLeft".to_owned(), 99.0);
    blendshape_hint.insert("browDownLeft".to_owned(), -4.0);

    let beat = BeatEntry {
        audio_cue_id: "cue-g141".to_owned(),
        chapter_id: "ch01".to_owned(),
        scene_id: "s01".to_owned(),
        speaker: "stelle".to_owned(),
        is_frame_narrator: false,
        kind: BeatKind::Dialogue,
        stage_zone: StageZone::Center,
        stereo_pan: 0.0,
        camera_shot: CameraShot::MediumTwoShot,
        lighting_mood: "storm".to_owned(),
        mood: Mood::Relief,
        intensity: 255,
        pace: Pace::Fast,
        pause_ms: 0,
        nv_tags: Vec::new(),
        facial_expression: "neutral".to_owned(),
        blendshape_hint,
        vocal_fx: VocalFx::None,
        text: "Hold position.".to_owned(),
        omnivoice_performance_text: None,
        qwen_performance_text: None,
        qwen_instruct: None,
    };

    let pose_a = map_beat_to_vrm_pose(&beat);
    let pose_b = map_beat_to_vrm_pose(&beat);
    assert_eq!(pose_a, pose_b);
    for (name, weight) in [
        ("happy", pose_a.happy),
        ("angry", pose_a.angry),
        ("sad", pose_a.sad),
        ("relaxed", pose_a.relaxed),
        ("surprised", pose_a.surprised),
        ("aa", pose_a.aa),
        ("ih", pose_a.ih),
        ("ou", pose_a.ou),
        ("ee", pose_a.ee),
        ("oh", pose_a.oh),
        ("blink", pose_a.blink),
    ] {
        assert!(
            weight.is_finite() && (0.0..=1.0).contains(&weight),
            "out-of-range weight for {name}: {weight}"
        );
    }
    assert!(pose_a.head_nod_deg.is_finite() && (-15.0..=15.0).contains(&pose_a.head_nod_deg));
    assert!(pose_a.head_tilt_deg.is_finite() && (-15.0..=15.0).contains(&pose_a.head_tilt_deg));
    assert_eq!(pose_a.blink, 1.0);
}
